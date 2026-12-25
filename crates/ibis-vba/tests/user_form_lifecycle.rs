// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use std::{collections::BTreeSet, sync::Arc};

use ibis_vba::{Host, HostError, HostEvent, parse_module};

#[test]
fn user_forms_load_independent_instances_and_honor_query_close() {
    let document = parse_module(
        r#"
Option Explicit
Public Counter As Long
Public Veto As Boolean
Private Sub UserForm_Initialize()
    Counter = 12
    Debug.Print "init", Counter
End Sub
Private Sub UserForm_QueryClose(Cancel As Integer, CloseMode As Integer)
    Debug.Print "query", Counter, CloseMode
    Cancel = Veto
End Sub
Private Sub UserForm_Terminate()
    Debug.Print "term", Counter
End Sub
"#,
    )
    .unwrap()
    .as_user_form();
    let program = parse_module(
        r#"
Option Explicit
Sub Exercise()
    Dim second As ProfileForm
    Dim current As Object
    Debug.Print UserForms.Count
    Load ProfileForm
    Load ProfileForm
    Set second = New ProfileForm
    second.Counter = 35
    Debug.Print UserForms.Count, UserForms(1) Is second, UserForms.Item(0) Is ProfileForm
    For Each current In UserForms
        Debug.Print current.Counter
    Next
    ProfileForm.Veto = True
    Unload ProfileForm
    Debug.Print UserForms.Count
    ProfileForm.Veto = False
    Unload ProfileForm
    Unload second
    Debug.Print UserForms.Count
    Set second = UserForms.Add("ProfileForm")
    Debug.Print TypeName(second), UserForms.Count
    Unload second
End Sub
"#,
    )
    .unwrap();
    let mut vba = program
        .load_with_classes(&[("ProfileForm", document)])
        .unwrap();
    let result = vba.invoke("Exercise", &[]).unwrap();
    assert_eq!(
        result.immediate_output,
        [
            "0",
            "init\t12",
            "init\t12",
            "2\tTrue\tTrue",
            "12",
            "35",
            "query\t12\t1",
            "2",
            "query\t12\t1",
            "term\t12",
            "query\t35\t1",
            "term\t35",
            "0",
            "init\t12",
            "ProfileForm\t1",
            "query\t12\t1",
            "term\t12"
        ]
    );
}

#[test]
fn nested_modal_forms_restore_the_previous_instance_and_skip_deactivate_on_unload() {
    #[derive(Default)]
    struct Dialogs {
        visible: BTreeSet<u64>,
        events: Vec<HostEvent>,
        nested: bool,
    }

    impl Host for Dialogs {
        fn load_project_form(&mut self, _: u64, _: &str, _: &Arc<()>) -> Result<(), HostError> {
            Ok(())
        }

        fn unload_project_form(&mut self, instance: u64) {
            self.visible.remove(&instance);
        }

        fn show_project_form(&mut self, instance: u64, modal: bool) -> Result<(), HostError> {
            assert!(modal);
            self.visible.insert(instance);
            Ok(())
        }

        fn project_form_visible(&self, instance: u64) -> bool {
            self.visible.contains(&instance)
        }

        fn wait_project_form_action(&mut self, instance: u64) -> Result<bool, HostError> {
            if self.nested {
                return Ok(true);
            }
            self.nested = true;
            self.events.push(HostEvent {
                procedure: "OpenChild".into(),
                arguments: Vec::new(),
                route: None,
                context: Some(instance),
            });
            Ok(false)
        }

        fn take_pending_events(&mut self) -> Vec<HostEvent> {
            std::mem::take(&mut self.events)
        }

        fn project_form_event(&self, event: &HostEvent) -> Option<u64> {
            event.context
        }
    }

    let form = parse_module(
        r#"
Public Level As Integer
Private Sub UserForm_Activate()
    Debug.Print "activate", Level
End Sub
Private Sub UserForm_Deactivate()
    Debug.Print "deactivate", Level
End Sub
Private Sub UserForm_QueryClose(Cancel As Integer, CloseMode As Integer)
    Debug.Print "close", Level, CloseMode
End Sub
Private Sub OpenChild()
    Dim child As ProfileForm
    Set child = New ProfileForm
    child.Level = 2
    child.Show vbModal
End Sub
"#,
    )
    .unwrap()
    .as_user_form();
    let program = parse_module(
        r#"
Sub Run()
    ProfileForm.Level = 1
    ProfileForm.Show vbModal
    Debug.Print UserForms.Count
End Sub
"#,
    )
    .unwrap();
    let mut host = Dialogs::default();
    let result = program
        .load_with_classes(&[("ProfileForm", form)])
        .unwrap()
        .invoke_with_host("Run", &[], &mut host)
        .unwrap();
    assert_eq!(
        result.immediate_output,
        [
            "activate\t1",
            "deactivate\t1",
            "activate\t2",
            "close\t2\t0",
            "activate\t1",
            "close\t1\t0",
            "0",
        ]
    );
    assert!(host.visible.is_empty());
}

#[test]
fn named_form_factories_keep_computed_instances_distinct_and_update_indexed_lookup() {
    let form = parse_module("Public Counter As Long\n")
        .unwrap()
        .as_user_form();
    let program = parse_module(
        r#"
Option Explicit
Sub Main()
    Dim first As Object, second As Object
    Const suffix As Long = &H1&
    Set first = UserForms.Add(Name:="UserForm" & suffix)
    Set second = UserForms.Add(name:="UserForm" & &O1)
    first.Counter = 9
    second.Counter = 31
    Debug.Print UserForms.Count, first.Counter, second.Counter
    Unload first
    Debug.Print UserForms.Count, UserForms.Item(Index:=0) Is second
    Unload second
    Debug.Print UserForms.Count
End Sub
"#,
    )
    .unwrap();
    let mut runtime = program.load_with_classes(&[("UserForm1", form)]).unwrap();
    let result = runtime.invoke("Main", &[]).unwrap();
    assert_eq!(result.immediate_output, ["2\t9\t31", "1\tTrue", "0"]);
}

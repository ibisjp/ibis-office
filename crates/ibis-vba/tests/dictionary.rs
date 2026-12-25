// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use ibis_vba::{AutomationClass, Host, parse_module_with_bindings};

struct Standalone;
impl Host for Standalone {}

#[test]
fn portable_dictionary_uses_vba_default_members_keys_and_object_identity() {
    let code = r#"
Option Compare Text

Sub Main()
    Dim d As Tools.Dictionary, other As Object, nested As Object, key As Variant
    Set d = New Tools.Dictionary
    d.CompareMode = vbUseCompareOption
    d.Add Item:=10, Key:="First"
    d(2) = 20
    Debug.Print TypeName(d), TypeOf d Is Tools.Dictionary, d.Exists("FIRST"), d.Exists("2")
    Debug.Print d("first"), d.Item(2)
    d.Key("First") = "Renamed"
    Set nested = CreateObject("Scripting.Dictionary")
    Set d.Item("Child") = nested
    Set other = d("child")
    Debug.Print other Is nested, d.Count
    For Each key In d
        Debug.Print key
    Next
    Debug.Print IsEmpty(d("Missing")), d.Exists("Missing"), d.Count
    On Error Resume Next
    d.Add "RENAMED", 0
    Debug.Print Err.Number
    Err.Clear
    d.CompareMode = vbBinaryCompare
    Debug.Print Err.Number
    d.Remove "missing"
    d.RemoveAll
    Debug.Print d.Count, UBound(d.Keys)
    Set other = GetObject("", "Scripting.Dictionary")
    Debug.Print other Is d, other.Count
End Sub
"#;
    let module = parse_module_with_bindings(code, &[], &[], &Default::default()).unwrap();
    let mut session = module
        .load_with_bindings(
            &[],
            &[AutomationClass {
                name: "Tools.Dictionary".into(),
                program_id: "Scripting.Dictionary".into(),
                object_type: "Dictionary".into(),
            }],
        )
        .unwrap();
    let result = session
        .invoke_with_host("Main", &[], &mut Standalone)
        .unwrap();
    assert_eq!(
        result.immediate_output,
        [
            "Dictionary\tTrue\tTrue\tFalse",
            "10\t20",
            "True\t3",
            "Renamed",
            "2",
            "Child",
            "True\tTrue\t4",
            "457",
            "5",
            "0\t-1",
            "False\t0",
        ]
    );
}

#[test]
fn numeric_dictionary_keys_keep_their_automation_types() {
    let result = ibis_vba::parse_module(
        r#"
Sub Main()
    Dim d As Object, k As Variant
    Set d = CreateObject("Scripting.Dictionary")
    d.Add True, "yes"
    d.Add CDate(2), "day"
    d.Add 0, "no"
    Debug.Print d.Exists(-1), d.Exists(2), d.Exists(False), d.Exists("0"), d.Exists(Empty)
    For Each k In d
        Debug.Print VarType(k)
    Next
    On Error Resume Next
    d.Add -1, "duplicate"
    Debug.Print Err.Number, d.Count
End Sub
"#,
    )
    .unwrap()
    .load()
    .unwrap()
    .invoke_with_host("Main", &[], &mut Standalone)
    .unwrap();
    assert_eq!(
        result.immediate_output,
        ["True\tTrue\tTrue\tFalse\tTrue", "11", "7", "2", "457\t3"]
    );
}

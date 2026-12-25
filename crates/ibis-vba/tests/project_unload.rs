// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use ibis_vba::{Host, Session, parse_module};
use std::collections::BTreeMap;

struct EmptyHost;
impl Host for EmptyHost {}

#[test]
fn closing_the_project_clears_roots_without_running_termination_callbacks() {
    let class = parse_module(
        r#"
Public Name As String
Public Peer As Resource
Private Sub Class_Terminate()
    Debug.Print Name
End Sub
"#,
    )
    .unwrap();
    let program = parse_module(
        r#"
Private held As Resource
Private items As Variant
Private cyclic As Resource
Public Sub SetUp()
    Static retained As Resource
    Dim contained As Resource
    Set held = New Resource
    held.Name = "module"
    Set retained = New Resource
    retained.Name = "static"
    Set contained = New Resource
    contained.Name = "array"
    items = Array(contained)
    Set cyclic = New Resource
    cyclic.Name = "cycle"
    Set cyclic.Peer = cyclic
End Sub
Public Sub ReleaseHeld()
    Set held = Nothing
End Sub
Public Sub HasState()
    Debug.Print held Is Nothing, IsEmpty(items), cyclic Is Nothing
End Sub
"#,
    )
    .unwrap();
    let mut session = program.load_with_classes(&[("Resource", class)]).unwrap();
    assert!(
        session
            .invoke("SetUp", &[])
            .unwrap()
            .immediate_output
            .is_empty()
    );
    assert_eq!(
        session.invoke("ReleaseHeld", &[]).unwrap().immediate_output,
        ["module"]
    );
    let mut host = EmptyHost;
    let result =
        Session::unload_project([(0, &mut session)].into(), &mut BTreeMap::new(), &mut host);
    assert!(result.immediate_output.is_empty());
    assert_eq!(
        session.invoke("HasState", &[]).unwrap().immediate_output,
        ["True\tTrue\tTrue"]
    );
}

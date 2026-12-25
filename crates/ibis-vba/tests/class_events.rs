// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use ibis_vba::parse_module;

#[test]
fn with_events_delivers_byref_updates_in_connection_order_and_detaches_on_assignment() {
    let publisher = parse_module(
        r#"
Public Event Ready(ByRef amount As Long, ByVal phase As String)

Public Sub Fire()
    Dim amount As Long
    amount = 10
    RaiseEvent Ready(amount, "fire")
    Debug.Print "sent", amount
End Sub
"#,
    )
    .unwrap();
    let listener = parse_module(
        r#"
Private WithEvents publisher As Publisher
Private label As String
Private detach As Boolean

Public Sub Attach(ByVal source As Publisher, ByVal name As String, ByVal oneShot As Boolean)
    Set publisher = source
    label = name
    detach = oneShot
End Sub

Private Sub publisher_Ready(ByRef amount As Long, ByVal phase As String)
    Debug.Print label, amount, phase
    amount = amount + 1
    phase = "changed"
    If detach Then Set publisher = Nothing
End Sub
"#,
    )
    .unwrap();
    let program = parse_module(
        r#"
Sub Run()
    Dim source As Publisher
    Dim first As Listener
    Dim second As Listener
    Set source = New Publisher
    Set first = New Listener
    Set second = New Listener
    second.Attach source, "B", False
    first.Attach source, "A", True
    source.Fire
    source.Fire
    first.Attach source, "A", False
    second.Attach source, "B", False
    source.Fire
End Sub
"#,
    )
    .unwrap();
    let mut session = program
        .load_with_classes(&[("Publisher", publisher), ("Listener", listener)])
        .unwrap();
    let result = session.invoke("Run", &[]).unwrap();
    assert_eq!(
        result.immediate_output,
        [
            "B\t10\tfire",
            "A\t11\tfire",
            "sent\t12",
            "B\t10\tfire",
            "sent\t11",
            "A\t10\tfire",
            "B\t11\tfire",
            "sent\t12",
        ]
    );
}

#[test]
fn event_declarations_reject_invalid_handlers_and_raises_before_execution() {
    for source in [
        "Sub Fire()\nIf False Then RaiseEvent Missing\nEnd Sub",
        "Event Ready(ByVal count As Long)\nSub Fire()\nRaiseEvent Ready\nEnd Sub",
        "Private Event Hidden()\n",
        "Public Event Name_WithUnderscore()\n",
        "Event Ready(Optional index As Long)\n",
        "Private WithEvents source As New Publisher\n",
        "Private WithEvents sources() As Publisher\n",
        "Private WithEvents source As Object\n",
    ] {
        assert!(parse_module(source).is_err(), "{source}");
    }
}

#[test]
fn event_handler_contract_is_checked_when_class_modules_are_linked() {
    let root = parse_module(
        "Sub Run()
End Sub",
    )
    .unwrap();
    let publisher = parse_module("Public Event Ready(ByRef value As Long)").unwrap();
    let listener = parse_module(
        "Private WithEvents source As Publisher
Private Sub source_Ready(ByVal value As Long)
End Sub",
    )
    .unwrap();
    let error = root
        .load_with_classes(&[("Publisher", publisher), ("Listener", listener)])
        .err()
        .expect("invalid listener contract");
    assert!(error.message.contains("source_ready"));
}

// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

#[test]
fn resume_retries_the_faulting_next_without_restarting_the_for() {
    let module = ibis_vba::parse_module(
        r#"
Private headers As Long

Sub Run()
    Dim counter As Integer, visits As Long
    On Error GoTo Repair
100 For counter = StartAt() To 32767
        visits = visits + 1
        If visits = 2 Then Exit For
120 Next
    Debug.Print headers, visits, counter, Err.Number, Erl
    Exit Sub
Repair:
    Debug.Print Err.Number, Erl
    counter = 32766
    Resume
End Sub

Private Function StartAt() As Integer
    headers = headers + 1
    StartAt = 32767
End Function
"#,
    )
    .unwrap();
    let result = module.load().unwrap().invoke("Run", &[]).unwrap();
    assert_eq!(result.immediate_output, ["6\t120", "1\t2\t32767\t0\t0"]);
}

#[test]
fn resume_next_leaves_the_faulting_loop_and_preserves_the_outer_loop() {
    let module = ibis_vba::parse_module(
        r#"
Sub Run()
    Dim outer As Long, inner As Integer
    On Error GoTo Recover
    For outer = 1 To 2
        For inner = 32767 To 32767
            Debug.Print outer, inner
        Next
        Debug.Print "after", Err.Number
    Next
    Exit Sub
Recover:
    Debug.Print "fault", Err.Number
    Resume Next
End Sub
"#,
    )
    .unwrap();
    let result = module.load().unwrap().invoke("Run", &[]).unwrap();
    assert_eq!(
        result.immediate_output,
        [
            "1\t32767", "fault\t6", "after\t0", "2\t32767", "fault\t6", "after\t0"
        ]
    );
}

#[test]
fn nested_conversion_applies_single_rounding_before_the_outer_long_conversion() {
    let module = ibis_vba::parse_module(
        r#"
#Const Rounded = CLng(CSng(16777217#))
#If Rounded <> 16777216 Then
    Wrong conditional compilation result
#End If

Sub Run()
    Dim result As Long
    On Error Resume Next
    result = 1
    result = CLng(CSng(2147483647#))
    Debug.Print result, Err.Number
    Err.Clear
    result = CLng(2147483647#)
    Debug.Print result, Err.Number
    result = CLng(CSng(1E40))
    Debug.Print result, Err.Number
    Debug.Print DefaultRounded()
End Sub

Private Function DefaultRounded(Optional ByVal value As Long = CLng(CSng(16777217#))) As Long
    DefaultRounded = value
End Function
"#,
    )
    .unwrap();
    let result = module.load().unwrap().invoke("Run", &[]).unwrap();
    assert_eq!(
        result.immediate_output,
        ["1\t6", "2147483647\t0", "2147483647\t6", "16777216"]
    );
}

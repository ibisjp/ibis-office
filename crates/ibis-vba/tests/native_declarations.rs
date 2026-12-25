// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use ibis_vba::{Host, HostError, Value, parse_module};

struct NativeQueries;

impl Host for NativeQueries {
    fn call_declared_procedure(
        &mut self,
        library: &str,
        entry: &str,
        arguments: &mut [Value],
        by_ref: &[bool],
    ) -> Result<(Value, i32), HostError> {
        assert_eq!(library, "kernel32.dll");
        match (entry, arguments, by_ref) {
            ("GetCurrentProcessId", [], []) => Ok((Value::Long(42), 0)),
            ("QueryPerformanceCounter", [counter], [true]) => {
                assert_eq!(counter, &Value::LongLong(0));
                *counter = Value::LongLong(450);
                Ok((Value::Long(1), 0))
            }
            _ => Err(HostError::new(453, "Unknown native entry point")),
        }
    }
}

#[cfg(target_pointer_width = "64")]
#[test]
fn declares_native_calls_with_aliases_and_writable_parameters() {
    let module = parse_module(r##"
Option Explicit
Private Declare PtrSafe Function GetCurrentProcessId Lib "kernel32.dll" () As Long
Private Declare PtrSafe Function Counter Lib "kernel32.dll" Alias "QueryPerformanceCounter" (ByRef result As LongLong) As Long
Private Declare PtrSafe Sub Unused Lib "kernel32.dll" Alias "#99" (ByRef unused As Any)
Private Const Seed As Long = 3
Sub Probe()
    Dim number As LongLong
    Debug.Print Seed, GetCurrentProcessId(), Counter(result:=number), number, Err.LastDllError
    On Error Resume Next
    Unused number
    Debug.Print Err.Number
End Sub
"##).unwrap();
    let results = module
        .load()
        .unwrap()
        .invoke_with_host("Probe", &[], &mut NativeQueries)
        .unwrap();
    assert_eq!(results.immediate_output, ["3\t42\t1\t450\t0", "453"]);
    let results = module.load().unwrap().invoke("Probe", &[]).unwrap_err();
    assert_eq!(results.number, 48);
}

#[cfg(target_pointer_width = "64")]
#[test]
fn diagnoses_non_ptrsafe_declarations_on_a_64_bit_runtime() {
    let diagnostic = parse_module(
        r#"
Declare Function ProcessId Lib "kernel32" () As Long
Sub Probe()
End Sub
"#,
    )
    .expect_err("The declaration requires PtrSafe");
    assert!(diagnostic.message.contains("PtrSafe"));
}

#[test]
fn err_object_aliases_share_the_current_runtime_error_and_default_number() {
    let program = parse_module(
        r#"
Option Explicit
Sub Probe()
    Dim remembered As VBA.ErrObject, number As Long
    Set remembered = Err
    Debug.Print TypeName(remembered), (remembered Is VBA.Err)
    On Error Resume Next
    remembered.Raise Description:="example", Number:=513, Source:="Workbook"
    Debug.Print Err.Number, remembered.Description, Err.Source
    number = remembered
    Debug.Print number, CallByName(remembered, "Number", VbGet)
    CallByName remembered, "Clear", VbMethod
    Debug.Print Err.Number, remembered.LastDllError
    remembered.Number = 5
    Debug.Print Err, remembered
End Sub
"#,
    )
    .unwrap();
    let output = program.load().unwrap().invoke("Probe", &[]).unwrap();
    assert_eq!(
        output.immediate_output,
        [
            "ErrObject\tTrue",
            "513\texample\tWorkbook",
            "513\t513",
            "0\t0",
            "5\t5",
        ]
    );
}

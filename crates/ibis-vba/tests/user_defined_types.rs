// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use std::collections::BTreeMap;

use ibis_vba::{ConstantModule, Host, ProjectConstants, parse_module, parse_module_with_bindings};

#[test]
fn lset_reinterprets_equal_record_storage_and_rejects_object_slots() {
    let module = parse_module(
        r#"
Private Type Whole
    Number As Long
End Type
Private Type Words
    Lower As Integer
    Upper As Integer
End Type
Private Type HasReference
    Item As Object
End Type

Sub Main()
    Dim number As Whole, words As Words, ref As HasReference
    number.Number = &H12345678
    LSet words = number
    Debug.Print Hex$(words.Lower), Hex$(words.Upper)
    words.Upper = &H3210
    LSet number = words
    Debug.Print Hex$(number.Number)
    On Error Resume Next
    LSet ref = number
    Debug.Print Err.Number
End Sub
"#,
    )
    .unwrap();
    let evaluation = module.load().unwrap().invoke("Main", &[]).unwrap();
    assert_eq!(
        evaluation.immediate_output,
        ["5678\t1234", "32105678", "13"]
    );
}

#[test]
fn records_copy_by_value_and_address_nested_fields() {
    let module = parse_module(r#"
Private Type Item
    Quantity As Long
    Code As String * 4
    Values(1 To 3) As Integer
End Type

Private Type Entry
    Content As Item
    Dynamic() As Integer
End Type

Private Sub Offset(ByRef value As Long)
    value = value + 2
End Sub

Private Sub Bump(ByRef value As Integer)
    value = value + 1
End Sub

Sub RunAll()
    Dim source As Entry, duplicate As Entry
    source.Content.Quantity = 8
    source.Content.Code = "ab"
    source.Content.Values(3) = 29
    duplicate = source
    With duplicate.Content
        Offset .Quantity
        .Values(3) = 13
        Bump .Values(3)
        Mid$(.Code, 2, 1) = "Q"
        Debug.Print .Quantity, .Values(3), Len(.Code)
    End With
    Debug.Print Left$(source.Content.Code, 2), Left$(duplicate.Content.Code, 2)
    ReDim duplicate.Dynamic(2 To 3)
    duplicate.Dynamic(2) = 12
    ReDim Preserve duplicate.Dynamic(2 To 4)
    Debug.Print duplicate.Dynamic(2), UBound(duplicate.Dynamic)
    Erase duplicate.Dynamic
    Debug.Print Len(source.Content), LenB(source.Content)
    Debug.Print source.Content.Quantity, source.Content.Values(3), TypeName(source), VarType(source), IsObject(source)
    On Error Resume Next
    duplicate.Content.Values(0) = 7
    Debug.Print Err.Number, duplicate.Content.Values(3)
End Sub
"#).unwrap();
    let result = module.load().unwrap().invoke("RunAll", &[]).unwrap();
    assert_eq!(
        result.immediate_output,
        [
            "10\t14\t4",
            "ab\taQ",
            "12\t4",
            "14\t20",
            "8\t29\tEntry\t0\tFalse",
            "9\t14"
        ]
    );
}

#[test]
fn print_distinguishes_tab_and_spc_receivers_from_spacing_directives() {
    let module = parse_module(r#"
Private Type Printable
    Item As String
End Type
Sub Main()
    Dim Tab As Printable, Spc As Printable
    Tab.Item = "left"
    Spc.Item = "right"
    Debug.Print Tab.Item; Spc(1); Spc.Item
    Debug.Print Tab(3); "end"
End Sub
"#).unwrap();
    let result = module.load().unwrap().invoke("Main", &[]).unwrap();
    assert_eq!(result.immediate_output, ["left right", "  end"]);
}

#[test]
fn type_of_compares_record_identity_through_arrays_and_with_members() {
    let module = parse_module(
        r#"
Private Type Reading
    Amount As Long
End Type

Private Type OtherReading
    Amount As Long
End Type

Private Type Envelope
    Item As Reading
    Items(1 To 2) As Reading
End Type

Sub Main()
    Dim value As Reading
    Dim wrapped As Envelope
    Dim reference As Object
    Set reference = New Collection
    Debug.Print TypeOf value Is Reading, TypeOf value Is OtherReading
    Debug.Print TypeOf value Is Object, TypeOf reference Is Reading
    With wrapped
        Debug.Print TypeOf .Item Is Reading, TypeOf .Items(2) Is Reading
    End With
End Sub
"#,
    )
    .unwrap();
    let result = module.load().unwrap().invoke("Main", &[]).unwrap();
    assert_eq!(
        result.immediate_output,
        ["True\tFalse", "False\tFalse", "True\tTrue"]
    );
}

#[test]
fn linked_record_aliases_use_the_exported_layout_and_reject_private_types() {
    let types = r#"
Public Type Reading
    Amount As Long
End Type

Private Type InternalData
    Amount As Integer
End Type

Public Sub Adjust(ByRef current As Reading)
    current.Amount = current.Amount + 1
End Sub

Public Function MakeReading() As Reading
    MakeReading.Amount = 31
End Function
"#;
    let source = r#"
Sub RunAll()
    Dim current As Types.Reading
    current.Amount = 7
    Types.Adjust current
    Debug.Print current.Amount
    Debug.Print TypeOf current Is Reading, TypeOf current Is Types.Reading
    Debug.Print TypeOf Types.MakeReading() Is Types.Reading
End Sub
"#;
    let catalog = ProjectConstants::from_modules(
        &[
            ConstantModule {
                name: "Types",
                source: types,
                exports_constants: true,
                compiler_constants: &[],
            },
            ConstantModule {
                name: "Runner",
                source,
                exports_constants: true,
                compiler_constants: &[],
            },
        ],
        &[],
    );
    let types = parse_module_with_bindings(types, &[], &[], &catalog.in_module("Types")).unwrap();
    let runner =
        parse_module_with_bindings(source, &[], &[], &catalog.in_module("Runner")).unwrap();
    let mut helpers = BTreeMap::from([("types".into(), types.load().unwrap())]);
    struct EmptyHost;
    impl Host for EmptyHost {}
    let result = runner
        .load()
        .unwrap()
        .invoke_with_project("RunAll", &[], &mut helpers, &mut EmptyHost)
        .unwrap();
    assert_eq!(result.immediate_output, ["8", "True\tTrue", "True"]);
    let invalid = parse_module_with_bindings(
        "Sub Reject()\nDim value As Types.InternalData\nEnd Sub",
        &[],
        &[],
        &catalog.in_module("Runner"),
    )
    .unwrap();
    assert!(invalid.validate_declarations(&[]).is_err());
    let invalid_test = parse_module_with_bindings(
        "Sub Reject()\nDim current As Reading\nDebug.Print TypeOf current Is Types.InternalData\nEnd Sub",
        &[],
        &[],
        &catalog.in_module("Runner"),
    ).unwrap();
    assert!(invalid_test.validate_declarations(&[]).is_err());
}

// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use std::io::{BufReader, Cursor};

use ibis_vba::{Host, HostError, SequentialInput, parse_module};

struct BinaryFixture(Vec<u8>);

impl Host for BinaryFixture {
    fn open_sequential_input(&mut self, path: &str) -> Result<SequentialInput, HostError> {
        if path != "records.bin" {
            return Err(HostError::new(53, "File not found"));
        }
        Ok(SequentialInput {
            reader: Box::new(BufReader::new(Cursor::new(self.0.clone()))),
            length: self.0.len() as u32,
        })
    }
}

#[test]
fn binary_get_reads_record_fields_without_memory_padding() {
    let mut bytes = vec![11];
    bytes.extend(17_i32.to_le_bytes());
    bytes.extend(b"ABC");
    bytes.extend(2_u16.to_le_bytes());
    bytes.extend(b"xy");
    bytes.extend((-2_i16).to_le_bytes());
    bytes.extend(8_i16.to_le_bytes());
    let module = parse_module(r#"
Private Type Entry
    Code As Byte
    Count As Long
    Key As String * 3
    Comment As String
    Bins(1 To 2) As Integer
End Type

Sub ReadRecords()
    Dim sample As Entry
    Open "records.bin" For Binary As #1
    Get #1, , sample
    Debug.Print sample.Code, sample.Count, sample.Key, sample.Comment, sample.Bins(1), sample.Bins(2)
    Debug.Print Len(sample), EOF(1)
    Close #1
End Sub
"#).unwrap();
    let result = module
        .load()
        .unwrap()
        .invoke_with_host("ReadRecords", &[], &mut BinaryFixture(bytes))
        .unwrap();
    assert_eq!(
        result.immediate_output,
        ["11\t17\tABC\txy\t-2\t8", "16\tTrue"]
    );
}

#[test]
fn binary_get_reads_native_scalar_and_array_types_before_reporting_eof() {
    let mut bytes = 7_i32.to_le_bytes().to_vec();
    bytes.extend(b"abc");
    bytes.extend(3_i16.to_le_bytes()); // Variant vbLong
    bytes.extend(99_i32.to_le_bytes());
    for integer in [-5_i16, 9, 17, 21] {
        bytes.extend(integer.to_le_bytes());
    }
    let module = parse_module(
        r#"
Sub ReadRecords()
    Dim number As Long
    Dim text As String
    Dim boxed As Variant
    Dim values(1 To 2, -2 To -1) As Integer
    text = "   "
    Open "records.bin" For Binary Access Read As #1
    Get #1, 1, number
    Get #1, , text
    Get #1, , boxed
    Get #1, , values
    Debug.Print number, text, VarType(boxed), boxed, FileAttr(1, 1)
    Debug.Print values(1, -2), values(2, -2), values(1, -1), values(2, -1)
    Debug.Print Loc(1), Seek(1), LOF(1), EOF(1)
    On Error Resume Next
    Get #1, , number
    Debug.Print Err.Number, number
    Close #1
End Sub
"#,
    )
    .unwrap();
    let result = module
        .load()
        .unwrap()
        .invoke_with_host("ReadRecords", &[], &mut BinaryFixture(bytes))
        .unwrap();
    assert_eq!(
        result.immediate_output,
        [
            "7\tabc\t3\t99\t32",
            "-5\t9\t17\t21",
            "21\t22\t21\tTrue",
            "62\t7"
        ]
    );
}

#[test]
fn random_get_uses_record_offsets_and_checks_maximum_record_size() {
    let record = |value: i32| [value.to_le_bytes(), [0; 4]].concat();
    let fixture = [record(32), record(-12), record(77)].concat();
    let module = parse_module(
        r#"
Sub ReadRecords()
    Dim number As Long
    Open "records.bin" For Random Access Read As #1 Len = 8
    Get #1, 2, number
    Debug.Print number, Loc(1), Seek(1), FileAttr(1, 1)
    Get #1, , number
    Debug.Print number, EOF(1)
    Seek #1, 1
    Get #1, , number
    Debug.Print number
    Close #1
    Open "records.bin" For Random Access Read As #2 Len = 2
    On Error Resume Next
    Get #2, , number
    Debug.Print Err.Number, number
    Close
End Sub
"#,
    )
    .unwrap();
    let result = module
        .load()
        .unwrap()
        .invoke_with_host("ReadRecords", &[], &mut BinaryFixture(fixture))
        .unwrap();
    assert_eq!(
        result.immediate_output,
        ["-12\t2\t3\t4", "77\tTrue", "32", "59\t32"]
    );
}

#[test]
fn random_get_allocates_a_dynamic_array_using_its_record_descriptor() {
    let mut bytes = Vec::new();
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(3_u32.to_le_bytes());
    bytes.extend((-4_i32).to_le_bytes());
    for number in [5_i16, 7, 12] {
        bytes.extend(number.to_le_bytes());
    }
    bytes.extend([0; 16]);
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(u32::MAX.to_le_bytes());
    bytes.extend(i32::MAX.to_le_bytes());
    bytes.extend([0; 6]);
    let module = parse_module(
        r#"
Sub ReadRecords()
    Dim values() As Integer
    Open "records.bin" For Random Access Read As #1 Len = 16
    Get #1, , values
    Debug.Print LBound(values), UBound(values), values(-4), values(-2)
    Get #1, , values
    On Error Resume Next
    Debug.Print LBound(values)
    Debug.Print Err.Number
    Err.Clear
    ReDim values(0 To 0)
    values(0) = 41
    Get #1, , values
    Debug.Print Err.Number, values(0)
    Close
End Sub
"#,
    )
    .unwrap();
    let result = module
        .load()
        .unwrap()
        .invoke_with_host("ReadRecords", &[], &mut BinaryFixture(bytes))
        .unwrap();
    assert_eq!(result.immediate_output, ["-4\t-2\t5\t12", "9", "59\t41"]);
}

#[test]
fn random_get_preserves_multidimensional_bounds_and_text_element_lengths() {
    let mut bytes = 2_u16.to_le_bytes().to_vec();
    for (count, lower) in [(2_u32, -3_i32), (2, 9)] {
        bytes.extend(count.to_le_bytes());
        bytes.extend(lower.to_le_bytes());
    }
    for text in [b"a".as_slice(), b"longer", b"", b"last"] {
        bytes.extend((text.len() as u16).to_le_bytes());
        bytes.extend(text);
    }
    let size = bytes.len();
    let module = parse_module(&format!(
        r#"
Sub ReadRecords()
    Dim labels() As String
    Open "records.bin" Access Read As #1 Len = {size}
    Get #1, , labels
    Debug.Print LBound(labels, 1), UBound(labels, 1), LBound(labels, 2), UBound(labels, 2)
    Debug.Print labels(-3, 9), labels(-2, 9), Len(labels(-3, 10)), labels(-2, 10)
    Close
End Sub
"#
    ))
    .unwrap();
    let evaluation = module
        .load()
        .unwrap()
        .invoke_with_host("ReadRecords", &[], &mut BinaryFixture(bytes))
        .unwrap();
    assert_eq!(
        evaluation.immediate_output,
        ["-3\t-2\t9\t10", "a\tlonger\t0\tlast"]
    );
}

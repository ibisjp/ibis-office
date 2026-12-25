// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use ibis_vba::{Host, HostError, ObjectHandle, Value, parse_module};

struct Outputs;
impl Host for Outputs {
    fn global(&mut self, name: &str, _: &[Value]) -> Result<Option<Value>, HostError> {
        Ok((name == "probe").then_some(Value::Object(ObjectHandle(1))))
    }

    fn writable_parameters(
        &self,
        _: ObjectHandle,
        name: &str,
        _: usize,
    ) -> Result<Vec<(usize, i16, bool)>, HostError> {
        Ok(match name {
            "rewrite" => vec![(0, 8192 | 19, false)],
            "conflict" => vec![(0, 8192 | 19, false), (1, 8192 | 23, false)],
            "u32s" | "invalidu32s" => vec![(0, 8192 | 19, true)],
            "alias" => vec![(0, 3, false), (1, 3, true)],
            "outputs" | "failure" | "invalid" => vec![(0, 3, false), (1, 12, true)],
            "locked" => vec![(0, 3, false)],
            "objects" | "badobject" => vec![(0, 9, false), (1, 13, true)],
            "nativeints" => vec![(0, 22, false), (1, 22, true)],
            "wideints" => vec![(0, 16, false), (1, 21, true)],
            "optionalout" => vec![(0, 3, true)],
            _ => vec![],
        })
    }

    fn member_parameter_names(
        &self,
        _: ObjectHandle,
        name: &str,
    ) -> Result<Option<Vec<String>>, HostError> {
        Ok((name == "optionalout").then(|| vec!["Affected".into(), "Options".into()]))
    }

    fn member_with_references(
        &mut self,
        _: ObjectHandle,
        name: &str,
        arguments: &[Value],
        references: &[Option<usize>],
        inputs: &[&Value],
    ) -> Result<(Value, Vec<Value>), HostError> {
        if name == "rewrite" {
            assert_eq!(references, [Some(0)]);
            let Value::Array(array) = inputs[0] else {
                panic!("expected widened array");
            };
            assert_eq!(array.bounds(), &[(-2, -2)]);
            assert_eq!(array.value_at(&[-2]), Some(Value::LongLong(4_294_967_295)));
            let replacement = ibis_vba::VbaArray::from_typed_automation_values(
                20,
                vec![(4, 5)],
                vec![Value::LongLong(0), Value::LongLong(2_147_483_648)],
            )
            .unwrap();
            return Ok((Value::Empty, vec![Value::Array(Box::new(replacement))]));
        }
        if name == "u32s" || name == "invalidu32s" {
            let (kind, item) = if name == "u32s" {
                (20, Value::LongLong(4_294_967_295))
            } else {
                (3, Value::Long(-1))
            };
            let array = ibis_vba::VbaArray::from_typed_automation_values(
                kind, vec![(-2, -2)], vec![item],
            ).unwrap();
            return Ok((Value::Empty, vec![Value::Array(Box::new(array))]));
        }
        if name == "alias" {
            assert_eq!(references, [Some(0), Some(0)]);
            assert_eq!(inputs, [&Value::Long(5)]);
            return Ok((Value::Empty, vec![Value::Long(7)]));
        }
        if name == "locked" {
            assert_eq!(references, [Some(0), None]);
            assert_eq!(arguments[1], Value::Long(10));
            assert_eq!(inputs, [&Value::Long(7)]);
            return Ok((Value::Empty, vec![Value::Long(9)]));
        }
        if name == "optionalout" {
            assert_eq!(arguments[1], Value::Long(9));
            if arguments[0] == Value::Missing {
                assert_eq!(references, [None, None]);
                assert!(inputs.is_empty());
                return Ok((Value::Text("omitted".into()), Vec::new()));
            }
            assert_eq!(references, [Some(0), None]);
            assert_eq!(inputs, [&Value::Long(0)]);
            return Ok((Value::Text("supplied".into()), vec![Value::Long(23)]));
        }
        assert_eq!(references, [Some(0), Some(1)]);
        match name {
            "outputs" => Ok((
                Value::Empty,
                vec![Value::Long(12), Value::Text("complete".into())],
            )),
            "failure" => Err(HostError::new(5, "Rejected")),
            "nativeints" => {
                assert_eq!(inputs, [&Value::Long(5), &Value::Empty]);
                Ok((Value::Empty, vec![Value::Long(6), Value::Long(i32::MIN)]))
            }
            "wideints" => {
                assert_eq!(inputs, [&Value::Integer(-128), &Value::Empty]);
                let largest = Value::from_decimal_parts(i128::from(u64::MAX), 0).unwrap();
                Ok((Value::Empty, vec![Value::Integer(127), largest]))
            }
            "invalid" => Ok((
                Value::Empty,
                vec![Value::Integer(4), Value::Text("incorrect".into())],
            )),
            "objects" | "badobject" => {
                assert_eq!(inputs[0], &Value::Object(ObjectHandle(1)));
                let output = if name == "objects" {
                    inputs[0].clone()
                } else {
                    Value::Long(12)
                };
                Ok((Value::Empty, vec![Value::Nothing, output]))
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn omitted_automation_output_arguments_have_no_reference_slot() {
    let module = parse_module(r#"
Sub Run()
    Dim affected As Long
    Debug.Print Probe.OptionalOut(,9&)
    Debug.Print Probe.OptionalOut(Options:=9&)
    Debug.Print Probe.OptionalOut(Options:=9&, Affected:=affected), affected
End Sub
"#).unwrap();
    let result = module.load().unwrap().invoke_with_host("Run", &[], &mut Outputs).unwrap();
    assert_eq!(result.immediate_output, ["omitted", "omitted", "supplied\t23"]);
}

#[test]
fn native_int_references_bind_as_vba_long_values() {
    let module = parse_module(r#"
Sub Run()
    Dim n As Long, output As Variant
    Dim narrow As Integer, wide As Variant
    n = 5
    Probe.NativeInts n, output
    Debug.Print n, VarType(output), output
    narrow = -128
    Probe.WideInts narrow, wide
    Debug.Print narrow, VarType(wide), wide
    On Error Resume Next
    Probe.NativeInts 12, output
    Debug.Print Err.Number
End Sub
"#).unwrap();
    let result = module.load().unwrap().invoke_with_host("Run", &[], &mut Outputs).unwrap();
    assert_eq!(result.immediate_output, ["6\t3\t-2147483648", "127\t14\t18446744073709551615", "13"]);
}

#[test]
fn dispatch_and_unknown_references_accept_object_slots_and_reject_scalar_outputs() {
    let module = parse_module(
        r#"
Sub Run()
    Dim input As Object, output As Variant
    Set input = Probe
    Probe.Objects input, output
    Debug.Print input Is Nothing, output Is Probe
    Set input = Probe
    On Error Resume Next
    Probe.BadObject input, output
    Debug.Print Err.Number, input Is Probe, output Is Probe
    Err.Clear
    Probe.Objects 12, output
    Debug.Print Err.Number, output Is Probe
End Sub
"#,
    )
    .unwrap();
    let result = module
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut Outputs)
        .unwrap();
    assert_eq!(
        result.immediate_output,
        ["True\tTrue", "13\tTrue\tTrue", "13\tTrue"]
    );
}

#[test]
fn scalar_outputs_keep_aliases_and_publish_changes_only_on_success() {
    let module = parse_module(
        r#"Sub Run()
    Dim n As Long, output As Variant
    n = 5
    Probe.Alias n, n
    Debug.Print n
    Probe.Outputs n, output
    Debug.Print n, output
    On Error Resume Next
    Probe.Failure n, output
    Debug.Print Err.Number, n, output
    Err.Clear
    Probe.Invalid n, output
    Debug.Print Err.Number, n, output
End Sub"#,
    )
    .unwrap();
    let result = module
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut Outputs)
        .unwrap();
    assert_eq!(
        result.immediate_output,
        ["7", "12\tcomplete", "5\t12\tcomplete", "13\t12\tcomplete"]
    );
}

#[test]
fn array_elements_remain_aliased_and_locked_during_later_argument_evaluation() {
    let module = parse_module(
        r#"
Private values() As Long
Private Function TryResize() As Long
    On Error Resume Next
    ReDim values(0 To 3)
    TryResize = Err.Number
End Function
Sub Run()
    ReDim values(0 To 1)
    values(0) = 5
    Probe.Alias values(0), values(0)
    Probe.Locked values(0), TryResize()
    Debug.Print values(0), UBound(values)
    ReDim Preserve values(0 To 3)
    Debug.Print values(0), UBound(values)
End Sub
"#,
    )
    .unwrap();
    let run = module
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut Outputs)
        .unwrap();
    assert_eq!(run.immediate_output, ["9\t1", "9\t3"]);
}

#[test]
fn metadata_only_classes_never_request_host_activation() {
    struct NoActivation;
    impl Host for NoActivation {
        fn global(&mut self, name: &str, _: &[Value]) -> Result<Option<Value>, HostError> {
            assert_ne!(name, "createobject", "metadata cannot authorize activation");
            Ok(None)
        }
    }

    let class = ibis_vba::AutomationClass {
        name: "Vendor.Widget".into(),
        object_type: "Vendor.Widget".into(),
        program_id: String::new(),
    };
    let module = parse_module(
        r#"
Sub Main()
    Dim item As Vendor.Widget, lazy As New Vendor.Widget
    On Error Resume Next
    Set item = New Vendor.Widget
    Debug.Print Err.Number
    Err.Clear
    Set item = lazy
    Debug.Print Err.Number
End Sub
"#,
    )
    .unwrap();
    let result = module
        .load_with_bindings(&[], &[class])
        .unwrap()
        .invoke_with_host("Main", &[], &mut NoActivation)
        .unwrap();
    assert_eq!(result.immediate_output, ["429", "429"]);
}

#[test]
fn unsigned_output_arrays_preserve_bounds_and_validate_before_writeback() {
    let module = parse_module(r#"
Sub Run()
    Dim results As Variant
    Probe.U32s results
    Debug.Print VarType(results), LBound(results), results(-2)
    On Error Resume Next
    Probe.InvalidU32s results
    Debug.Print Err.Number, results(-2)
    Err.Clear
    Dim wrong() As Long
    Probe.U32s wrong
    Debug.Print Err.Number
End Sub
"#).unwrap();
    let result = module.load().unwrap().invoke_with_host("Run", &[], &mut Outputs).unwrap();
    assert_eq!(result.immediate_output, ["8212\t-2\t4294967295", "13\t4294967295", "13"]);
}

#[test]
fn widened_inout_arrays_reject_conflicting_wire_aliases_and_accept_replacement() {
    let module = parse_module(
        r#"
Sub Run()
    Dim results As Variant
    Probe.U32s results
    On Error Resume Next
    Probe.Conflict results, results
    Debug.Print Err.Number, results(-2)
    On Error GoTo 0
    Probe.Rewrite results
    Debug.Print VarType(results), LBound(results), UBound(results), results(5)
End Sub
"#,
    )
    .unwrap();
    let result = module
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut Outputs)
        .unwrap();
    assert_eq!(
        result.immediate_output,
        ["13\t4294967295", "8212\t4\t5\t2147483648"]
    );
}

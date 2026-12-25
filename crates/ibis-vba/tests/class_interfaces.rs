// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use ibis_vba::parse_module;

#[test]
fn expression_class_references_link_even_in_unreachable_code() {
    for (statement, name) in [
        ("Set item = New MissingClass", "MissingClass"),
        ("If TypeOf item Is MissingClass Then Stop", "MissingClass"),
        ("If TypeOf item Is Tools.Dictionary Then Stop", "Tools.Dictionary"),
    ] {
        let source = format!(
            "Sub Main()\nEnd Sub\n\nPrivate Sub Uncalled()\nDim item As Object\nIf False Then\n{statement}\nEnd If\nEnd Sub"
        );
        let module = parse_module(&source).unwrap();
        let diagnostic = module.validate_declarations(&[]).unwrap_err();
        assert_eq!(&source[diagnostic.range.start..diagnostic.range.end], name);
        assert_eq!(diagnostic.range.line, 7);
        assert!(diagnostic.message.contains(&name.to_lowercase()));
        let error = module.load().err().expect("the project may not start");
        assert_eq!(error.number, 35);
        assert_eq!(error.range, Some(diagnostic.range));
    }
}

#[test]
fn expression_class_references_resolve_classes_from_other_modules() {
    let source = r#"
Sub Main()
    Dim item As Object
    Set item = New Customer
    Debug.Print TypeOf item Is Customer, TypeOf item Is Object
End Sub
"#;
    let module = parse_module(source).unwrap();
    module.validate_declarations(&["Customer".into()]).unwrap();
    let result = module
        .load_with_classes(&[("Customer", parse_module("").unwrap())])
        .unwrap()
        .invoke("Main", &[])
        .unwrap();
    assert_eq!(result.immediate_output, ["True\tTrue"]);
}

#[test]
fn implements_exposes_private_implementations_through_the_correct_interface_view() {
    let contract = parse_module(
        r#"
Public Function Increase(ByRef count As Long, ByVal units As Long) As Long
End Function
Public Property Get Text() As String
Attribute Text.VB_UserMemId = 0
End Property
Public Property Let Text(ByVal value As String)
End Property
"#,
    )
    .unwrap();
    let class = parse_module(
        r#"
Implements ICounter
Private label As String

Private Function ICounter_Increase(ByRef counter As Long, ByVal stepSize As Long) As Long
    counter = counter + stepSize
    ICounter_Increase = counter
End Function
Private Property Get ICounter_Text() As String
    ICounter_Text = label
End Property
Private Property Let ICounter_Text(ByVal value As String)
    label = value
End Property
Public Function Increase(ByRef count As Long, ByVal units As Long) As Long
    Increase = -1
End Function
"#,
    )
    .unwrap();
    let main = parse_module(
        r#"
Sub Run()
    Dim real As Counter
    Dim via As ICounter
    Dim count As Long
    Set real = New Counter
    Set via = real
    Debug.Print TypeOf real Is ICounter, real Is via
    Debug.Print via.Increase(units:=3, count:=count), count
    Debug.Print real.Increase(count, 3), count
    via.Text = "implementation"
    Debug.Print via.Text, CStr(via)
    Debug.Print CallByName(via, "Text", vbGet)
    Set real = via
    Debug.Print TypeOf via Is Counter
End Sub
"#,
    )
    .unwrap();
    let result = main
        .load_with_classes(&[("ICounter", contract), ("Counter", class)])
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
    assert_eq!(
        result.immediate_output,
        [
            "True\tTrue",
            "3\t3",
            "-1\t3",
            "implementation\timplementation",
            "implementation",
            "True"
        ]
    );
}

#[test]
fn a_linked_class_requires_all_interface_members_and_matching_parameter_mechanisms() {
    let main = parse_module("Sub Main()\nEnd Sub").unwrap();
    let interface = parse_module("Public Sub Assign(ByRef value As Long)\nEnd Sub").unwrap();
    for source in [
        "Implements ITarget",
        "Implements ITarget\nPrivate Sub ITarget_Assign(ByVal value As Long)\nEnd Sub",
    ] {
        let class = parse_module(source).unwrap();
        let error = main
            .load_with_classes(&[("ITarget", interface.clone()), ("Target", class)])
            .err()
            .expect("invalid implementation rejected while linking");
        assert!(error.message.contains("itarget.assign"));
    }
}

#[test]
fn matching_interface_defaults_are_compared_after_constant_evaluation() {
    let main = parse_module(
        "Sub Main()\nDim item As IMeasure\nSet item = New Measure\nDebug.Print item.Read()\nEnd Sub",
    )
    .unwrap();
    let interface = parse_module(
        "Public Function Read(Optional ByVal units As Long = 1 + 1) As Long\nEnd Function",
    )
    .unwrap();
    let implementation = |default| {
        parse_module(&format!(
            "Implements IMeasure\nPrivate Function IMeasure_Read(Optional ByVal count As Long = {default}) As Long\nIMeasure_Read = count\nEnd Function"
        ))
        .unwrap()
    };
    let error = main
        .load_with_classes(&[
            ("IMeasure", interface.clone()),
            ("Measure", implementation(3)),
        ])
        .err()
        .expect("different optional defaults are incompatible");
    assert!(error.message.contains("imeasure.read"), "{error:?}");

    let result = main
        .load_with_classes(&[("IMeasure", interface), ("Measure", implementation(2))])
        .unwrap()
        .invoke("Main", &[])
        .unwrap();
    assert_eq!(result.immediate_output, ["2"]);
}

#[test]
fn variant_interface_fields_expose_both_value_and_object_assignments() {
    let contract = parse_module("Public Payload As Variant").unwrap();
    let class = r#"
Implements IData
Private storage As Variant

Private Property Get IData_Payload() As Variant
    If IsObject(storage) Then
        Set IData_Payload = storage
    Else
        IData_Payload = storage
    End If
End Property

Private Property Let IData_Payload(ByVal value As Variant)
    storage = value
End Property
"#;
    let main = parse_module(
        r#"
Sub Main()
    Dim item As IData
    Set item = New DataHolder
    item.Payload = 7
    Debug.Print item.Payload
    Set item.Payload = New Collection
    Debug.Print TypeOf item.Payload Is Collection
End Sub
"#,
    )
    .unwrap();
    let error = main
        .load_with_classes(&[
            ("IData", contract.clone()),
            ("DataHolder", parse_module(class).unwrap()),
        ])
        .err()
        .expect("a Variant field has no Property Set implementation");
    assert!(error.message.contains("idata.payload"), "{error:?}");

    let class = format!(
        "{class}\nPrivate Property Set IData_Payload(ByVal value As Variant)\nSet storage = value\nEnd Property"
    );
    let result = main
        .load_with_classes(&[
            ("IData", contract),
            ("DataHolder", parse_module(&class).unwrap()),
        ])
        .unwrap()
        .invoke("Main", &[])
        .unwrap();
    assert_eq!(result.immediate_output, ["7", "True"]);
}

#[test]
fn interface_linking_rejects_overlapping_prefixes_and_public_member_underscores() {
    let main = parse_module("Sub Main()\nEnd Sub").unwrap();
    let empty = parse_module("").unwrap();
    let ambiguous = parse_module("Implements IValue\nImplements IValue_Extended").unwrap();
    let error = main
        .load_with_classes(&[
            ("IValue", empty.clone()),
            ("IValue_Extended", empty),
            ("Container", ambiguous),
        ])
        .err()
        .expect("ambiguous interface prefixes are invalid");
    assert!(error.message.contains("ivalue_"), "{error:?}");

    let contract = parse_module("Public Function Get_Value() As Long\nEnd Function").unwrap();
    let implementation = parse_module(
        "Implements IValue\nPrivate Function IValue_Get_Value() As Long\nEnd Function",
    )
    .unwrap();
    let error = main
        .load_with_classes(&[("IValue", contract), ("Container", implementation)])
        .err()
        .expect("an interface member cannot contain an underscore");
    assert!(error.message.contains("ivalue.get_value"), "{error:?}");
}

#[test]
fn property_value_parameter_is_by_value_in_interface_implementations() {
    let main = parse_module("Sub Main()\nDim item As IValue\nSet item = New Holder\nitem.Amount = 12\nDebug.Print item.Amount\nEnd Sub").unwrap();
    let contract = parse_module(
        "Public Property Get Amount() As Long\nEnd Property\nPublic Property Let Amount(ByRef value As Long)\nEnd Property",
    )
    .unwrap();
    let implementation = parse_module(
        "Implements IValue\nPrivate stored As Long\nPrivate Property Get IValue_Amount() As Long\nIValue_Amount = stored\nEnd Property\nPrivate Property Let IValue_Amount(ByVal input As Long)\nstored = input\nEnd Property",
    )
    .unwrap();
    let result = main
        .load_with_classes(&[("IValue", contract), ("Holder", implementation)])
        .unwrap()
        .invoke("Main", &[])
        .unwrap();
    assert_eq!(result.immediate_output, ["12"]);
}

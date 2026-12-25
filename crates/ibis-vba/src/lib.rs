// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! VBA language services for ibisOffice.

mod array;
mod collation;
mod conditional;
mod date;
mod execute;
mod financial;
mod format_picture;
mod hijri;
mod host;
mod immediate_output;
mod like_pattern;
mod regional;
mod source;
mod string_conversion;
mod syntax;
mod value;

pub use source::{SourceError, SourceRange, Token, TokenKind, tokenize};

pub use syntax::{
    ConstantModule, Module, ProjectConstants, line_label_prefix, parse_module,
    parse_module_with_bindings, parse_module_with_constants, parse_module_with_enum_types,
    public_enum_headers,
};

pub use array::VbaArray;
pub use array::indices as array_indices;
pub use execute::{
    AutomationClass, ClassObject, DebugAction, DebugCallFrame, DebugCondition, DebugLocalWatch,
    DebugLocation, DebugStop, Debugger, Evaluation, ExecutionTrace, RuntimeError, Session,
    TraceEvent, TraceKind, TraceLocal,
};
pub use host::{
    Host, HostError, HostEvent, InputBoxRequest, MessageBoxRequest, MessageBoxResult, ObjectHandle,
    SequentialFileReader, SequentialInput,
};
pub use value::Value;

#[cfg(test)]
mod tests {
    use super::{Host, Value, parse_module};

    #[test]
    fn relational_aliases_work_in_expressions_and_conditional_compilation() {
        let output = parse_module(
            r#"
#If 3 => 3 And 2 < = 3 Then
Const Selected = 1
#Else
Const Selected = 0
#End If

Sub Run()
    Dim value As Boolean
    value = 1 + 2 => 3
    Debug.Print Selected, value, 3 =< 3, 1 >< 3
    Debug.Print 4 > = 3, 4 < > 4, 4 => 5, 4 =< 3
    If Not (4 =< 3) And 3 >< 2 Then Debug.Print "selected"
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "1\tTrue\tTrue\tTrue",
                "True\tFalse\tFalse\tFalse",
                "selected",
            ]
        );
    }

    #[test]
    fn select_case_accepts_different_relational_token_orders() {
        let output = parse_module(
            r#"
Dim calls As Long

Private Function Limit(ByVal value As Integer) As Integer
    calls = calls + 1
    Limit = value
End Function

Sub Run()
    Select Case 4
        Case Is => Limit(5), >< Limit(4), =< Limit(4), Is > = Limit(0)
            Debug.Print "matched", calls
        Case Else
            Debug.Print "missed"
    End Select
    Select Case 2
        Case Is > < 3
            Debug.Print "not equal"
    End Select
    Select Case 4
        Case Is > = 4
            Debug.Print "at least"
    End Select
    Select Case 4
        Case Is < = 4
            Debug.Print "at most"
    End Select
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            ["matched\t3", "not equal", "at least", "at most"]
        );
        assert!(parse_module("Sub Run()\nSelect Case 0\nCase Is =>\nEnd Select\nEnd Sub").is_err());
    }

    #[test]
    fn object_identity_remains_boolean_when_an_operand_is_variant() {
        let output = parse_module(
            r#"
Sub Run()
    Dim item As Variant, limit As Integer
    Set item = Nothing
    limit = 32767
    Debug.Print VarType(item Is Nothing), 0 - (item Is Nothing)
    On Error Resume Next
    Debug.Print limit - (item Is Nothing)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CVar(limit) - (item Is Nothing)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(output.immediate_output, ["11\t1", "6", "32768", "0"]);

        let error =
            parse_module("#Const item = Nothing\n#If 32767 - (item Is Nothing) Then\n#End If")
                .unwrap_err();
        assert_eq!(error.range.line, 2);
        assert_eq!(error.message, "Overflow");
    }

    #[test]
    fn keeps_currency_and_decimal_exact_when_coercing_and_calculating() {
        let module = parse_module(
            r#"
Sub Main()
    Dim cash As Currency, dec As Variant
    Dim portions(0) As Currency
    cash = 0.1@ + 0.2@
    portions(0) = CCur("1.23455")
    Debug.Print VarType(cash), VarType(portions), cash, portions(0)
    dec = CDec("79228162514264337593543950335")
    Debug.Print TypeName(dec), dec - CDec("79228162514264337593543950334")
    Debug.Print CDec("0.1") + CDec("0.2") = CDec("0.3"), CDec("2.5") / 4
    Debug.Print VarType(Int(-2.75@)), Int(-2.75@), VarType(Fix(CDec("-2.75")))
    Debug.Print CCur("-922337203685477.5808")
    On Error Resume Next
    cash = CCur("922337203685477.5808")
    Debug.Print Err.Number, cash
    Err.Clear
    dec = dec + CDec(1)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            [
                "6\t8198\t0.3\t1.2346",
                "Decimal\t1",
                "True\t0.625",
                "6\t-3\t14",
                "-922337203685477.5808",
                "6\t0.3",
                "6",
            ]
        );
        assert!(parse_module("Sub Main()\nDim bad As Decimal\nEnd Sub").is_err());
    }

    #[test]
    fn mixed_fixed_point_operators_apply_the_vba_division_type_table() {
        let result = parse_module(include_str!("../tests/fixtures/fixed_point_parity.bas"))
            .unwrap()
            .load()
            .unwrap()
            .invoke("FixedPointParity", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "Decimal\t3.25\tDecimal\t2.5",
                "Decimal\t1.6\tDecimal\t0.625",
                "Decimal\t0.5\tDouble\t0.5",
                "Decimal\tDouble",
                "Double\tCurrency",
                "6",
                "11",
                "11",
                "11",
                "Double\t1\t64\t-4\t4",
                "5",
                "5",
            ]
        );
    }

    #[test]
    fn decimal_addition_checks_exact_magnitude_before_rounding() {
        let module = parse_module(
            r#"
Sub Run()
    Dim maximum As Variant, beforeMaximum As Variant, tiny As Currency
    maximum = CDec("79228162514264337593543950335")
    beforeMaximum = CDec("79228162514264337593543950334")
    tiny = 0.0001@
    Debug.Print VarType(maximum - tiny), maximum - tiny = maximum
    Debug.Print beforeMaximum + 0.9999@ = maximum
    Debug.Print beforeMaximum + 1@ = maximum, -beforeMaximum - 1@ = -maximum
    On Error Resume Next
    Debug.Print maximum + tiny
    Debug.Print Err.Number
    Err.Clear
    Debug.Print -maximum - tiny
    Debug.Print Err.Number
    Err.Clear
    Debug.Print beforeMaximum + CDec("1.0000000000000000000000000001")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Run", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["14	True", "True", "True	True", "6", "6", "6"]
        );
    }

    #[test]
    fn decimal_division_checks_exact_magnitude_before_rounding() {
        let module = parse_module(
            r#"
Sub Run()
    Dim limit As Variant, divisor As Variant
    limit = CDec("79228162514264337593543950335")
    divisor = CDec("0.9999999999999999999999999993")
    Debug.Print limit / CDec(1) = limit, -limit / CDec(1) = -limit
    Debug.Print CDec("7922816251426433759354395033.5") / CDec("0.1") = limit
    Debug.Print CDec("79228162514264337593543950279") / divisor = limit - 1
    On Error Resume Next
    Debug.Print CDec("79228162514264337593543950280") / divisor
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CDec("79228162514264337593543950280") / -divisor
    Debug.Print Err.Number
    Err.Clear
    Debug.Print limit / CDec(0)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Run", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["True	True", "True", "True", "6", "6", "11"]
        );
    }

    #[test]
    fn decimal_product_checks_exact_magnitude_before_rounding() {
        let module = parse_module(
            r#"
Sub Run()
    Dim limit As Variant
    limit = CDec("79228162514264337593543950335")
    Debug.Print limit * 1@ = limit, -limit * 1@ = -limit
    Debug.Print CDec("79212320050254286736196710992") * 1.0002@ = limit - 1
    Debug.Print CDec("79228162514264337593543950279") * CDec("1.0000000000000000000000000007") = limit - 1
    On Error Resume Next
    Debug.Print CDec("79212320050254286736196710993") * 1.0002@
    Debug.Print Err.Number
    Err.Clear
    Debug.Print -1.0002@ * CDec("79212320050254286736196710993")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CDec("79228162514264337593543950280") * CDec("1.0000000000000000000000000007")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Run", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["True\tTrue", "True", "True", "6", "6", "6"]
        );
    }

    #[test]
    fn currency_product_checks_exact_magnitude_before_rounding() {
        let module = parse_module(
            r#"
Sub Run()
    Dim positive As Currency, negative As Currency
    positive = 922337203685477.5807@
    negative = CCur("-922337203685477.5808")
    Debug.Print VarType(positive * 1@), positive * 1@ = positive, negative * 1@ = negative
    Debug.Print 922244979187558.8248@ * 1.0001@ = positive, -922244979187558.8249@ * 1.0001@ = negative
    Debug.Print 0.0001@ * 0.5@ = 0@, 0.0003@ * 0.5@ = 0.0002@
    On Error Resume Next
    Debug.Print 921968416318950.0007@ * 1.0004@
    Debug.Print Err.Number
    Err.Clear
    Debug.Print -921968416318950.0008@ * 1.0004@
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Run", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["6	True	True", "True	True", "True	True", "6", "6"]
        );
    }

    #[test]
    fn currency_literals_accept_d_exponents_without_losing_fixed_point_precision() {
        let program = parse_module(
            r#"
#Const Rate = 1.25D0@
#If Rate = 1.25@ Then
Const Selected = True
#Else
Const Selected = False
#End If
Sub Run()
    Debug.Print Selected, VarType(1.2345D2@), 1.2345D2@ = 123.45@
    Debug.Print 1.23445d0@ = 1.2344@, 1.23455d0@ = 1.2346@, -1.23445d0@ = -1.2344@
    Debug.Print 9.223372036854775807D14@ = 922337203685477.5807@
    Debug.Print 5D-5@ = 0@, 15D-5@ = 0.0002@
    On Error Resume Next
    Debug.Print 9.223372036854775808D14@
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let output = program.load().unwrap().invoke("Run", &[]).unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "True\t6\tTrue",
                "True\tTrue\tTrue",
                "True",
                "True\tTrue",
                "6"
            ]
        );
    }

    #[test]
    fn currency_tokens_apply_the_exact_bound_before_rounding() {
        let module = parse_module(
            r#"
Sub Run()
    Debug.Print 922337203685477.58070@ = 922337203685477.5807@
    Debug.Print 922337203685477.58069@ = 922337203685477.5807@
    Debug.Print 0D999999999999999999999@ = 0@
    On Error Resume Next
    Debug.Print 922337203685477.58071@
    Debug.Print Err.Number
    Err.Clear
    Debug.Print 00009223372036854775807000001D-10@
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Run", &[]).unwrap();
        assert_eq!(result.immediate_output, ["True", "True", "True", "6", "6"]);
    }

    #[test]
    fn single_arithmetic_promotes_variant_before_out_of_range_rounding() {
        let module = parse_module(
            r#"
Sub Run()
    Dim endpoint As Single, small As Single, boxed As Variant, result As Variant
    endpoint = 340282346638528859811704183484516925440!
    small = 1E30!
    boxed = endpoint
    result = boxed + small
    Debug.Print VarType(result), CDbl(result) > CDbl(endpoint)
    result = -boxed - small
    Debug.Print VarType(result), CDbl(result) < -CDbl(endpoint)
    Debug.Print VarType(endpoint - small), endpoint - small = endpoint
    Debug.Print VarType(boxed + 1!), VarType(endpoint + 0!)
    On Error Resume Next
    Debug.Print endpoint + 1!
    Debug.Print Err.Number
    Err.Clear
    Debug.Print endpoint + small
    Debug.Print Err.Number
    Err.Clear
    Debug.Print -endpoint - small
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Run", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["5\tTrue", "5\tTrue", "4\tTrue", "5\t4", "6", "6", "6"]
        );
    }

    #[test]
    fn floating_tokens_apply_the_exact_bound_before_rounding() {
        let module = parse_module(
            r#"
Sub Run()
    Debug.Print VarType(340282346638528859811704183484516925440!), 3.402823466385288598D38! = 340282346638528859811704183484516925440!
    Debug.Print VarType(1.79769313486231570D308#), 1.79769313486231570D308# = 1.7976931348623157E308
    On Error Resume Next
    Debug.Print 340282346638528859811704183484516925441!
    Debug.Print Err.Number
    Err.Clear
    Debug.Print 1.79769313486231571D308#
    Debug.Print Err.Number
    Err.Clear
    Debug.Print 1.79769313486231571E308
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Run", &[]).unwrap();
        assert_eq!(result.immediate_output, ["4	True", "5	True", "6", "6", "6"]);
    }

    #[test]
    fn regional_numeric_coercion_distinguishes_bad_syntax_from_overflow() {
        struct French;
        impl Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let output = parse_module(
            r#"
Sub Run()
    Debug.Print CDbl("  - €1,25 D + 1 ") = -12.5
    Debug.Print CDbl(",5") = 0.5, CDbl("5,") = 5, IsNumeric("NaN"), IsNumeric("+Inf")
    On Error Resume Next
    Debug.Print CDbl("NaN")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CSng("+Infinity")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CDbl("1E999")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CDate("1E999")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CDbl(",E+1")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut French)
        .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "True",
                "True\tTrue\tFalse\tFalse",
                "13",
                "13",
                "6",
                "13",
                "13"
            ]
        );
    }

    #[test]
    fn parses_single_literals_and_localized_strings_at_their_own_precision() {
        struct French;
        impl Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let output = parse_module(
            r#"
Sub Run()
    Dim nextSingle As Single, parsed As Single
    nextSingle = 1.00000011920928955078125!
    parsed = "1,000000059604644775390626"
    Debug.Print parsed = nextSingle, CSng("1,000000059604644775390625") = 1!
    Debug.Print CSng("1,000000059604644775390624") = 1!
    Debug.Print CSng("-1,000000059604644775390626D+0") = -nextSingle
    Debug.Print 1.000000059604644775390626! = nextSingle
    Debug.Print 1.000000059604644775390625! = 1!
    Debug.Print CSng("7e-999") = 0!, VarType(parsed)
    On Error Resume Next
    Debug.Print CSng("1e40")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CSng("bad")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut French)
        .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "True\tTrue",
                "True",
                "True",
                "True",
                "True",
                "True\t4",
                "6",
                "13"
            ]
        );
    }

    #[test]
    fn converts_binary_floating_point_to_currency_without_early_rounding() {
        let output = parse_module(
            r#"
Sub Run()
    Debug.Print CCur(900719925474099.125#), CCur(-900719925474099.125#)
    Debug.Print CCur(0.031249999999999997#), CCur(0.03125#), CCur(0.031250000000000007#)
    Debug.Print CCur(0.031250004!), CCur(-0.031250004!), CCur(CDate(-1.25))
    Debug.Print CCur(922337203685477.5#), CCur(-922337203685477.5#)
    On Error Resume Next
    Debug.Print CCur(922337203685477.625#)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CCur(-922337203685477.625#)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "900719925474099.125\t-900719925474099.125",
                "0.0312\t0.0312\t0.0313",
                "0.0313\t-0.0313\t-1.25",
                "922337203685477.5\t-922337203685477.5",
                "6",
                "6",
            ]
        );
    }

    #[test]
    fn rounds_fixed_point_values_once_when_converting_to_floating_point() {
        let output = parse_module(
            r#"
Sub Run()
    Dim cash As Currency, precise As Variant
    cash = CCur("356226800230570.5933")
    precise = CDec("9007199254740993.0001")
    Debug.Print CDbl(cash) = 356226800230570.56#, CDbl(-cash) = -356226800230570.56#
    Debug.Print (cash * 1#) = CDbl(cash), (precise / 1#) = 9007199254740994#
    Debug.Print CDbl(CSng(CDec("1.000000059604644775390625"))) = 1#
    Debug.Print CDbl(CSng(CDec("1.000000059604644775390625001"))) = 1.00000011920928955078125#
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            ["True\tTrue", "True\tTrue", "True", "True"]
        );
    }

    #[test]
    fn double_assignments_store_ieee_special_values_before_handling_errors() {
        let result = parse_module(include_str!("../tests/fixtures/fixed_point_parity.bas"))
            .unwrap()
            .load()
            .unwrap()
            .invoke("FloatingAssignmentParity", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "11\t1\tTrue",
                "6",
                "6",
                "11\t7",
                "6",
                "6",
                "11\tTrue",
                "11\tTrue",
                "11\tTrue",
                "11\t7",
            ]
        );
    }

    #[test]
    fn replace_preserves_unmatched_utf16_and_returns_the_requested_suffix() {
        let result = parse_module(r#"
Sub Run()
    Dim high As String, low As String, raw As String, result As String
    high = ChrW(&HD800)
    low = ChrW(&HDC00)
    raw = "a" & high & low & "z"
    result = Replace(raw, "z", "!", Start:=3)
    Debug.Print Len(result), AscW(result), Right$(result, 1)
    result = Replace(raw, "z", "!", Start:=3, Count:=0)
    Debug.Print Len(result), AscW(result), Right$(result, 1)
    result = Replace("a" & high & "b" & high, high, low, Count:=1, Compare:=vbBinaryCompare)
    Debug.Print Len(result), AscW(Mid$(result, 2, 1)), AscW(Right$(result, 1))
    result = Replace(high & "a" & low & "A", "A", "?", Count:=1, Compare:=vbTextCompare)
    Debug.Print Len(result), AscW(result), Mid$(result, 2, 1), AscW(Mid$(result, 3, 1)), Right$(result, 1)
    result = Replace("ab" & ChrB(7), "b", "z")
    Debug.Print LenB(result), Left$(result, 2), AscB(RightB(result, 1))
    Debug.Print Len(Replace(high & "a", "a", "b", Start:=3))
    On Error Resume Next
    result = Replace(Null, high, "x")
    Debug.Print Err.Number, LenB(result)
End Sub
"#)
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "2\t-9216\t!",
                "2\t-9216\tz",
                "4\t-9216\t-10240",
                "4\t-10240\t?\t-9216\tA",
                "5\taz\t7",
                "0",
                "94\t5"
            ]
        );
    }

    #[test]
    fn split_preserves_isolated_utf16_units_and_respects_code_unit_boundaries() {
        let result = parse_module(
            r#"
Option Base 1
Sub Run()
    Dim high As String, low As String, raw As String, parts As Variant
    high = ChrW(&HD800)
    low = ChrW(&HDC00)
    parts = Split("A" & high & "B" & high & "C", high, 2, vbBinaryCompare)
    Debug.Print LBound(parts), UBound(parts), parts(0), AscW(Mid$(parts(1), 2, 1))
    parts = Split(high & "A" & low & "a" & high, "a", -1, vbTextCompare)
    Debug.Print UBound(parts), AscW(parts(0)), AscW(parts(1)), AscW(parts(2))
    parts = Split("left" & "A" & high & low, "a" & high, -1, vbTextCompare)
    Debug.Print parts(0), AscW(parts(1))
    parts = Split("a" & high & low & "z", high, -1, vbBinaryCompare)
    Debug.Print parts(0), AscW(parts(1)), Right$(parts(1), 1)
    raw = "a|b" & ChrB(7)
    parts = Split(raw, "|")
    Debug.Print LenB(parts(1)), AscB(RightB(parts(1), 1)), LenB(Join(parts, "|"))
    parts = Split(high, "")
    Debug.Print UBound(parts), AscW(parts(0)), UBound(Split(high, "A", 0))
    parts = Split(ChrB(7), "|")
    Debug.Print LBound(parts), UBound(parts), LenB(parts(0)), AscB(parts(0))
    Debug.Print UBound(Split("", high)), UBound(Split("", "|"))
    On Error Resume Next
    parts = Split(raw, ChrB(7))
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "0\t1\tA\t-10240",
                "2\t-10240\t-9216\t-10240",
                "left\t-9216",
                "a\t-9216\tz",
                "3\t7\t7",
                "0\t-10240\t-1",
                "0\t0\t1\t7",
                "-1\t-1",
                "5",
            ]
        );
    }

    #[test]
    fn join_preserves_utf16_units_and_raw_bytes_in_strings_and_delimiters() {
        let result = parse_module(r#"
Sub Run()
    Dim high As String, low As String, result As String
    high = ChrW(&HD800)
    low = ChrW(&HDC00)
    result = Join(Array("a" & high, low & "b"), "|")
    Debug.Print Len(result), AscW(Mid$(result, 2, 1)), AscW(Mid$(result, 3, 1)), AscW(Mid$(result, 4, 1))
    result = Join(Array(high, low), "")
    Debug.Print Len(result), AscW(result), AscW(Right$(result, 1))
    result = Join(SourceArray:=Array("x", "y"), Delimiter:=ChrB(7))
    Debug.Print LenB(result), AscB(MidB(result, 3, 1)), AscB(MidB(result, 4, 1))
    Debug.Print Len(Join(Array(), high)), Join(Array("first", "second"))
    On Error Resume Next
    result = Join(Array(Null), high)
    Debug.Print Err.Number, LenB(result)
End Sub
"#)
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "5\t-10240\t124\t-9216",
                "2\t-10240\t-9216",
                "5\t7\t121",
                "0\tfirst second",
                "94\t5"
            ]
        );
    }

    #[test]
    fn string_case_preserves_isolated_code_units_and_an_odd_final_byte() {
        let result = parse_module(r#"
Sub Run()
    Dim raw As String, upper As String, lower As String
    raw = "a" & ChrW(&HD800) & "B!" & ChrW(&HDC00)
    upper = UCase$(raw)
    lower = LCase(raw)
    Debug.Print Len(upper), AscW(Left$(upper, 1)), AscW(Mid$(upper, 2, 1)), AscW(Right$(upper, 1))
    Debug.Print LenB(lower), AscW(Mid$(lower, 3, 1)), AscW(Mid$(lower, 4, 1)), AscW(Right$(lower, 1))
    raw = ChrW(97) & ChrB(7)
    upper = UCase$(raw)
    lower = StrConv(upper, vbLowerCase)
    Debug.Print LenB(upper), AscW(upper), AscB(RightB(upper, 1))
    Debug.Print LenB(lower), AscW(lower), AscB(RightB(lower, 1))
    Debug.Print IsNull(UCase(Null)), IsNull(LCase(Null))
    On Error Resume Next
    lower = LCase$(Null)
    Debug.Print Err.Number, LenB(lower)
End Sub
"#)
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "5\t65\t-10240\t-9216",
                "10\t98\t33\t-9216",
                "3\t65\t7",
                "3\t97\t7",
                "True\tTrue",
                "94\t3"
            ]
        );
    }

    #[test]
    fn clock_and_math_signatures_control_nested_numeric_arithmetic() {
        struct NearEpoch;
        impl Host for NearEpoch {
            fn local_clock(&self) -> (i32, f64) {
                (-1, 43_200.)
            }
        }

        let result = parse_module(
            r#"
Sub Run()
    Dim typedDay As Date, result As Double, zero As Double
    typedDay = Date
    Debug.Print VarType(Date - 657434.25), Date - 657434.25
    Debug.Print VarType(Now() - 657434), Now() - 657434
    Debug.Print VarType(VBA.Time - 657436), VBA.Time - 657436
    Debug.Print VarType(VBA.Date$), VarType(VBA.Time$), VarType(Timer), VarType(Rnd)
    On Error Resume Next
    result = typedDay - 657434.25
    Debug.Print Err.Number, result
    Err.Clear
    result = Sqr(4) / zero
    Debug.Print Err.Number, result > 1E300
    result = 0
    Err.Clear
    result = (Timer + 1&) / zero
    Debug.Print Err.Number, result > 1E300
    result = 0
    Err.Clear
    result = (Rnd + 1&) / zero
    Debug.Print Err.Number, result > 1E300
    result = 0
    Err.Clear
    result = (VBA.Rnd(0) + 1&) / zero
    Debug.Print Err.Number, result > 1E300
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut NearEpoch)
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "5\t-657435.25",
                "5\t-657435.5",
                "5\t-657435.5",
                "8\t8\t4\t4",
                "6\t0",
                "11\tTrue",
                "11\tTrue",
                "11\tTrue",
                "11\tTrue",
            ]
        );
    }

    #[test]
    fn keeps_nested_double_assignment_faults_in_evaluation_order() {
        let output = parse_module(
            r#"
Dim calls As Long

Private Function Number() As Double
    calls = calls + 1
    Number = 10
End Function

Sub Main()
    Dim result As Double, zero As Double, infinity As Double
    Dim variantZero As Variant
    variantZero = zero
    On Error Resume Next
    result = Number() + (-(Number() / zero) + Number())
    Debug.Print Err.Number, result > 1E300, calls
    Err.Clear
    infinity = result
    result = (infinity * zero) + Number()
    Debug.Print Err.Number, calls
    Err.Clear
    Debug.Print result = result
    Debug.Print Err.Number
    result = 42
    Err.Clear
    result = (Number() / variantZero) + Number()
    Debug.Print Err.Number, result, calls
    Err.Clear
    Debug.Print (Number() / zero) + Number()
    Debug.Print Err.Number, calls
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Main", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            ["11\tTrue\t2", "6\t2", "6", "11\t42\t3", "11\t4"]
        );
    }

    #[test]
    fn preserves_intrinsic_return_declarations_in_qualified_expressions() {
        let module = parse_module(
            r#"
Option Explicit
Sub Check()
    Dim n As Variant
    Dim result As Double, zero As Double
    n = 2
    Debug.Print VarType(VBA.CVar(32767) + 1), VarType(CVar(32767) + 1)
    Debug.Print VBA.Format(2, "0") = n, VBA.Format$(2, "0") = n
    Debug.Print Left("23", 1) = n, Left$("23", 1) = n
    Debug.Print VBA.Trim(" 2 ") = n, VBA.Trim$(" 2 ") = n
    Debug.Print VarType(VBA.CVDate(2958465) + 1)
    On Error Resume Next
    Debug.Print VBA.CDate(2958465) + 1
    Debug.Print Err.Number
    Err.Clear
    result = VBA.CDbl(1) / zero
    Debug.Print Err.Number, result > 1E300
End Sub
"#,
        )
        .unwrap();
        let output = module.load().unwrap().invoke("Check", &[]).unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "3\t3",
                "False\tTrue",
                "False\tTrue",
                "False\tTrue",
                "5",
                "6",
                "11\tTrue",
            ]
        );
    }

    #[test]
    fn rounds_numeric_strings_to_integral_types_without_float_precision_loss() {
        let result = parse_module(
            r#"
Sub Check()
    Debug.Print CInt("2.50000000000000000000000000000001"), CInt("-2.5"), CInt("3.5")
    Debug.Print CLng("2147483646.5000000001"), CLng("2147483646.5"), CLng("-2147483648.49")
    Debug.Print CLng("25 e - 1"), CLng("35d-1"), CLng("0E999999999999999999999999")
    Debug.Print CLng("7E-999999999999999999999999"), CLng("000.5001")
#If Win64 Then
    Debug.Print CLngLng("9223372036854775806.51"), CLngLng("9223372036854775806.5")
    Debug.Print CLngLng("-9223372036854775808.49")
#End If
    On Error Resume Next
    Debug.Print CLng("1E999999999999999999999999")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CLng(".")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Check", &[])
        .unwrap();
        let mut expected = vec![
            "3\t-2\t4",
            "2147483647\t2147483646\t-2147483648",
            "2\t4\t0",
            "0\t1",
        ];
        if cfg!(all(windows, target_pointer_width = "64")) {
            expected.extend([
                "9223372036854775807\t9223372036854775806",
                "-9223372036854775808",
            ]);
        }
        expected.extend(["6", "13"]);
        assert_eq!(result.immediate_output, expected);
    }

    #[test]
    fn decimal_text_rounds_the_same_way_in_plain_and_scientific_notation() {
        let output = parse_module(
            r#"
Sub Check()
    Dim tiny As String, atLimit As String
    tiny = "0." & String$(27, "0")
    atLimit = "7922816251426433759354395033"
    Debug.Print CDec(tiny & "05") = CDec("5e-29"), CDec(tiny & "05") = CDec(0)
    Debug.Print CDec(tiny & "25") = CDec("2.5e-28"), CDec(tiny & "25") = CDec("2e-28")
    Debug.Print CDec("-" & tiny & "25") = CDec("-2e-28"), CDec(tiny & "2501") = CDec("3e-28")
    Debug.Print CDec(tiny & "35") = CDec("4e-28"), CDec(0) + (tiny & "25") = CDec("2e-28")
    Debug.Print CDec(atLimit & "4.5") = CDec(atLimit & "4")
    Debug.Print CDec("-" & atLimit & "4.5") = CDec("-" & atLimit & "4")
    On Error Resume Next
    Debug.Print CDec(atLimit & "5.5")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CDec("1_0")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Check", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "True\tTrue",
                "True\tTrue",
                "True\tTrue",
                "True\tTrue",
                "True",
                "True",
                "6",
                "13",
            ]
        );
    }

    #[test]
    fn fixed_point_strings_preserve_rounding_and_handle_scientific_underflow() {
        let output = parse_module(
            r#"
Sub Check()
    Debug.Print CDec("2e-29") = CDec(0), CDec("11e-29") = CDec("1e-28")
    Debug.Print CDec("7e-9999") = CDec(0), CDec("1000000000000000000000000000000e-30") = CDec(1)
    Debug.Print CCur("0.00005"), CCur("0.000050000000000000000000000000000001")
    Debug.Print CCur("-0.000050000000000000000000000000000001"), CCur("5e-35")
    Debug.Print CCur(0) + "0.000050000000000000000000000000000001"
    Debug.Print CCur("922337203685477.58074999999999999999"), CCur("-922337203685477.58085")
    On Error Resume Next
    Debug.Print CCur("922337203685477.58075")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CDec("79228162514264337593543950336")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Check", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "True\tTrue",
                "True\tTrue",
                "0\t0.0001",
                "-0.0001\t0",
                "0.0001",
                "922337203685477.5807\t-922337203685477.5808",
                "6",
                "6",
            ]
        );
    }

    #[test]
    fn decimal_string_conversion_rejects_exact_out_of_range_values() {
        struct French;
        impl Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let result = parse_module(
            r#"
Sub Run()
    Dim limit As Variant
    limit = CDec("79228162514264337593543950335")
    Debug.Print CDec("79228162514264337593543950335,000") = limit
    Debug.Print CDec("79228162514264337593543950334,9999") = limit
    Debug.Print CDec("-7,9228162514264337593543950335E28") = -limit
    On Error Resume Next
    Debug.Print CDec("79228162514264337593543950335,01")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CDec("-7,9228162514264337593543950335000001E28")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut French)
        .unwrap();
        assert_eq!(result.immediate_output, ["True", "True", "True", "6", "6"]);
    }

    #[test]
    fn date_add_handles_month_ends_intervals_and_automation_epoch_crossings() {
        let module = parse_module(
            r#"
Sub Main()
    Dim d As Date
    d = DateAdd(date:=#1/31/2024 6 AM#, number:=1, interval:="M")
    Debug.Print Month(d), Day(d), Hour(d), VarType(d)
    Debug.Print Day(DateAdd("m", 1, #1/31/2023#)), Year(DateAdd("q", -1, d))
    Debug.Print CDbl(DateAdd("h", 6, CDate(-1.75)))
    Debug.Print Day(DateAdd("w", 1, #2/24/2024#)), Day(DateAdd("ww", 1, #2/24/2024#))
    Debug.Print Minute(DateAdd("n", 2.5, CDate(0))), Second(DateAdd("s", -1, CDate(0)))
    On Error Resume Next
    d = DateAdd("invalid", 0, d)
    Debug.Print Err.Number
    d = DateAdd("yyyy", -1, DateSerial(100, 1, 1))
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["2\t29\t6\t7", "28\t2023", "0", "25\t2", "2\t59", "5", "5"]
        );
    }

    #[test]
    fn evaluates_date_literals_calendar_components_and_ole_serial_numbers() {
        let module = parse_module(
            r#"
#If #1/1/2000# < #2/1/2000# Then
Const LeapDay As Date = #2/29/2024#
Sub Main()
    Dim d As Date, appointments(0) As Date
    d = DateSerial(2024, 3, 0)
    Debug.Print VarType(d), VarType(appointments), d = LeapDay
    Debug.Print Year(d), Month(d), Day(d), Day(d + 1)
    Debug.Print CDbl(CDate("1899-12-29 06:00")), CDbl(CDate("12:00 PM"))
    Debug.Print CDate(-1.75) > CDate(-1.25), Day(#12/30/1899#)
    Debug.Print Year(#January 1, 1993#), Year(#1 Jan 93#), CDbl(#12 p#)
    d = #1/1/2024 11:59:57 PM#
    Debug.Print Hour(d), Minute(d), Second(d), IsDate(d), IsDate("bad")
    Debug.Print Hour(DateValue(date:=d)), CDbl(TimeValue(time:=CDate(-1.25))), IsNull(TimeValue(Null))
    Debug.Print Year(DateValue("February 12, 1969")), Minute(TimeValue("2:24PM"))
    d = LeapDay
    On Error Resume Next
    d = CDate(2958466)
    Debug.Print Err.Number, d = LeapDay
End Sub
#End If
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            [
                "7\t8199\tTrue",
                "2024\t2\t29\t1",
                "-1.25\t0.5",
                "False\t30",
                "1993\t1993\t0.5",
                "23\t59\t57\tTrue\tFalse",
                "0\t0.25\tTrue",
                "1969\t24",
                "6\tTrue"
            ]
        );
        assert!(parse_module("Sub Main()\nDebug.Print #2/30/2024#\nEnd Sub").is_err());
    }

    #[test]
    fn reproduces_automation_week_number_on_the_last_iso_monday() {
        let output = parse_module(
            r#"
Sub Main()
    Dim d As Date, offset As Integer
    For offset = 0 To 4
        d = DateAdd("d", offset, #12/28/2003#)
        Debug.Print DatePart("ww", d, vbMonday, vbFirstFourDays), Format$(d, "ww", vbMonday, vbFirstFourDays)
    Next offset
    Debug.Print DatePart("ww", #12/29/2019#, vbSunday, vbFirstFourDays)
    Debug.Print DatePart("ww", #12/29/2003#, vbMonday, vbFirstFullWeek)
    Debug.Print DatePart("ww", #12/27/2004#, vbMonday, vbFirstFourDays)
    Debug.Print DatePart("ww", #12/29/1851#, vbMonday, vbFirstFourDays)
    Debug.Print DatePart("ww", #12/29/1856#, vbMonday, vbFirstFourDays)
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Main", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "52\t52", "53\t53", "1\t1", "1\t1", "1\t1", "1", "52", "53", "53", "1"
            ]
        );
    }

    #[test]
    fn coerces_regional_currency_text_to_automation_date_serials() {
        struct French;
        impl Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let output = parse_module(
            r#"
Sub Main()
    Dim d As Date
    d = "(1,25 €)"
    Debug.Print VarType(d), CDbl(d), d = "(1,25 €)", Hour(d)
    Debug.Print CDbl(VBA.CVDate("€1,5")), CDbl(CDate("1,5E0"))
    Debug.Print CDbl(CDate("€1,00001")) = 1.00001#
    Debug.Print Year(CDate("29 février 2024"))
    On Error Resume Next
    Debug.Print CDate("1,5 £")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CDate("3 000 000 €")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CDate("€1E400")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Main", &[], &mut French)
        .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "7\t-1.25\tTrue\t6",
                "1.5\t1.5",
                "True",
                "2024",
                "13",
                "6",
                "13"
            ]
        );
    }

    #[test]
    fn formats_numeric_sections_even_when_the_positive_section_is_literal() {
        struct English;
        impl Host for English {
            fn comparison_locale(&self) -> Option<&str> {
                Some("en-US")
            }
        }
        let output = parse_module(
            r#"
Sub Run()
    Dim picture As String
    picture = """Stock; available"";(0.00);""Out"";""Missing"""
    Debug.Print Format$(12.5@, picture), Format$(-12.5@, picture)
    Debug.Print Format$(0, picture), Format(Null, picture)
    picture = """Credit"";""Debit"";""Settled"";""Unknown"""
    Debug.Print Format$(10, picture), Format$(-10, picture), Format$(0, picture), Format(Null, picture)
    Debug.Print Format$(-10, """Credit"";;0"), Format$(0, """Credit"";;0")
    Debug.Print Format$("ab", "@;""Empty"""), Format(Null, "@;""Empty""")
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut English)
        .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "Stock; available\t(12.50)",
                "Out\tMissing",
                "Credit\tDebit\tSettled\tUnknown",
                "Credit\t0",
                "ab\tEmpty"
            ]
        );
    }

    #[test]
    fn formats_full_years_for_negative_automation_dates() {
        let output = parse_module(
            r#"
Sub Check()
    Dim early As Date
    early = DateSerial(100, 1, 1)
    Debug.Print CDbl(early), Format$(early, "yyyy/mm/dd"), Format$(early, "yy")
    Debug.Print Format$(DateSerial(999, 12, 31), "YYYY"), Format$(DateSerial(1000, 1, 1), "yyyy")
    Debug.Print Format$(early - 0.25, "yyyy/mm/dd hh:nn"), CDbl(early - 0.25)
    Debug.Print Format$(CDate(-1.75), "yyyy/mm/dd hh:nn"), CDate(-1.75) - CDate(-1.25)
    Debug.Print Format$(CDate(2958465), "yyyy/mm/dd")
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Check", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "-657434\t0100/01/01\t00",
                "0999\t1000",
                "0100/01/01 06:00\t-657434.25",
                "1899/12/29 18:00\t-0.5",
                "9999/12/31",
            ]
        );
    }

    #[test]
    fn compares_dates_to_serials_and_regional_text() {
        struct German;
        impl crate::Host for German {
            fn comparison_locale(&self) -> Option<&str> {
                Some("de-DE")
            }
        }
        let output = parse_module(
            r#"
Sub Main()
    Dim d As Date
    d = CDate(-1.75)
    Debug.Print d > -1.25, -1.25 < d, CDate(-0.5) = 0.5, d > CCur(-1.25)
    d = #2/29/2024#
    Debug.Print d = "29.02.2024", "1.3.2024" > d, IsNull(d = Null)
    Select Case d
        Case "28.02.2024" To "1.3.2024"
            Debug.Print "in range"
    End Select
    On Error Resume Next
    Debug.Print d = "bad date"
    Debug.Print Err.Number
    Err.Clear
    Debug.Print d < 2958466
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Main", &[], &mut German)
        .unwrap()
        .immediate_output;
        assert_eq!(
            output,
            [
                "False\tFalse\tFalse\tFalse",
                "True\tTrue\tTrue",
                "in range",
                "13",
                "6"
            ]
        );
    }

    #[test]
    fn resolves_automation_classes_by_reference_priority_and_qualification() {
        struct ActivationLog(Vec<String>);
        impl crate::Host for ActivationLog {
            fn global(
                &mut self,
                name: &str,
                arguments: &[Value],
            ) -> Result<Option<Value>, crate::HostError> {
                assert_eq!(name, "createobject");
                let [Value::Text(program_id)] = arguments else {
                    panic!("Expected an Automation program ID")
                };
                self.0.push(program_id.clone());
                Ok(Some(Value::Object(
                    crate::ObjectHandle(self.0.len() as u64),
                )))
            }

            fn object_type(&self, _object: crate::ObjectHandle) -> Option<&'static str> {
                Some("Counter")
            }
        }

        let module = parse_module(
            r#"
Sub Main()
    Dim preferred As Counter, qualified As Second.Counter
    Set preferred = New Counter
    Set qualified = New Second.Counter
End Sub
"#,
        )
        .unwrap();
        let binding = |name: &str, program_id: &str| crate::AutomationClass {
            name: name.into(),
            program_id: program_id.into(),
            object_type: "Counter".into(),
        };
        let mut bindings = [
            binding("Counter", "First.Counter"),
            binding("COUNTER", "Second.Counter"),
            binding("Second.Counter", "Second.Counter"),
        ];
        let run = |classes, bindings: &[crate::AutomationClass]| {
            let mut host = ActivationLog(Vec::new());
            module
                .load_with_bindings(classes, bindings)
                .unwrap()
                .invoke_with_host("Main", &[], &mut host)
                .unwrap();
            host.0
        };
        let local = [("Counter", parse_module("").unwrap())];
        assert_eq!(run(&local, &bindings), ["Second.Counter"]);
        assert_eq!(run(&[], &bindings), ["First.Counter", "Second.Counter"]);
        bindings.swap(0, 1);
        assert_eq!(run(&[], &bindings), ["Second.Counter", "Second.Counter"]);
    }

    #[test]
    fn byref_variant_bindings_promote_reads_but_keep_typed_assignment_storage() {
        let module = parse_module(
            r#"
Sub Run()
    Dim value As Integer, items(0 To 1) As Integer
    value = 32767
    items(1) = 32767
    Update value
    Update items(1)
    Debug.Print VarType(value), value, VarType(items(1)), items(1)
End Sub
Sub Update(ByRef alias As Variant)
    Dim sameText As Variant
    sameText = "32767"
    Debug.Print VarType(alias), VarType(alias + 1), alias + 1, Len(alias), alias = sameText
    On Error Resume Next
    alias = alias + 1
    Debug.Print Err.Number, alias
    Err.Clear
    RequiresInteger alias
    Debug.Print Err.Number
    Forward alias
End Sub
Sub RequiresInteger(ByRef typed As Integer)
    Err.Raise 5
End Sub
Sub Forward(ByRef alias As Variant)
    alias = 17.5
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Run", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "2\t3\t32768\t5\tFalse",
                "6\t32767",
                "13",
                "2\t3\t32768\t5\tFalse",
                "6\t32767",
                "13",
                "2\t18\t2\t18",
            ]
        );
    }

    #[test]
    fn for_each_uses_byref_variant_as_the_declared_control_type() {
        let module = parse_module(
            r#"
Sub Run()
    Dim value As Integer, cells(0 To 1) As Integer
    Iterate value, Array(3, "4")
    Iterate cells(1), Array(5, 6)
    Debug.Print VarType(value), value, VarType(cells(1)), cells(1)
    On Error Resume Next
    Iterate value, Array(7, 32768)
    Debug.Print Err.Number, value
End Sub
Sub Iterate(ByRef item As Variant, ByVal values As Variant)
    For Each item In values
        Debug.Print VarType(item), item
    Next item
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Run", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["2\t3", "2\t4", "2\t5", "2\t6", "2\t4\t2\t6", "2\t7", "6\t7"]
        );
    }

    #[test]
    fn parameterless_function_results_receive_remaining_index_arguments() {
        let mut main = parse_module(
            r#"
Sub Run()
    Dim data As Variant
    Debug.Print VarType(Fresh(Index:="answer") + 1), Fresh("answer") + 1
    Debug.Print Values(Pick())
    data = Values()
    Debug.Print data(1), LocalValue(3), PeerValues(1), VarType(TypedValues(1))
    On Error Resume Next
    Debug.Print TypedValues(2)
    Debug.Print Err.Number
End Sub
Private Function TypedValues() As Integer()
    Dim numbers(0 To 1) As Integer
    numbers(1) = 32767
    TypedValues = numbers
End Function
Private Function Fresh() As Collection
    Set Fresh = New Collection
    Fresh.Add CInt(32767), "answer"
End Function
Private Function Pick() As Long
    Debug.Print "index"
    Pick = 1
End Function
Private Function Values() As Variant
    Debug.Print "factory"
    Values = Array(3, 17)
End Function
Private Function LocalValue(ByVal index As Long) As Long
    LocalValue = index + 1
End Function
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        let peer = parse_module(
            "Public Function PeerValues() As Variant\nPeerValues = Array(6, 9)\nEnd Function",
        )
        .unwrap()
        .load()
        .unwrap();
        let mut project = [("Peer".into(), peer)].into();
        let result = main
            .invoke_with_project("Run", &[], &mut project, &mut crate::host::NoHost)
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "3\t32768",
                "factory",
                "index",
                "17",
                "factory",
                "17\t4\t9\t2",
                "9"
            ]
        );
    }

    #[test]
    fn qualified_parameterless_factories_index_their_results() {
        let factory = parse_module(
            r#"
Private Property Get Hidden() As Collection
    Set Hidden = New Collection
    Hidden.Add CInt(32767), "answer"
End Property
Public Function OwnValue() As Long
    OwnValue = Me.Hidden(Index:="answer") + 1
End Function
Public Property Get Numbers() As Integer()
    Dim data(0 To 1) As Integer
    data(1) = 23
    Numbers = data
End Property
"#,
        )
        .unwrap();
        let mut main = parse_module(
            r#"
Sub Run()
    Dim owner As New Factory, legacy As Object
    Set legacy = owner
    Debug.Print Peer.Values(1), Peer.Items(Index:="arg") + 1
    Debug.Print owner.OwnValue(), VarType(owner.Numbers(1)), owner.Numbers(1)
    Debug.Print legacy.Numbers(1), Peer.Capture(Pick())
    On Error Resume Next
    Debug.Print owner.Hidden("answer")
    Debug.Print Err.Number
End Sub
Private Function Pick() As Long
    Debug.Print "index"
    Pick = 1
End Function
"#,
        )
        .unwrap()
        .load_with_classes(&[("Factory", factory)])
        .unwrap();
        let peer = parse_module(
            r#"
Public Function Values() As Variant
    Values = Array(7, 17)
End Function
Public Property Get Items() As Collection
    Set Items = New Collection
    Items.Add CInt(32767), "arg"
End Property
Public Property Get Capture() As Variant
    Debug.Print "factory"
    Capture = Array(4, 28)
End Property
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        let mut project = [("Peer".into(), peer)].into();
        let result = main
            .invoke_with_project("Run", &[], &mut project, &mut crate::host::NoHost)
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "17\t32768",
                "32768\t2\t23",
                "factory",
                "index",
                "23\t28",
                "438"
            ]
        );
    }

    #[test]
    fn collection_item_retains_variant_arithmetic_promotion() {
        let module = parse_module(
            r#"
Sub Run()
    Dim items As New Collection
    items.Add CInt(32767), "integer"
    items.Add CDate(-657434), "date"
    Debug.Print VarType(items(1) + 1), VarType(items.Item(1) + 1), items.Item("integer") + 1
    Debug.Print VarType(items.Item("date") - 1), items.Item(2) - 1
    Debug.Print VarType(items.Count), items.Count
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Run", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["3\t3\t32768", "5\t-657435", "3\t2"]
        );
    }

    #[test]
    fn widens_arithmetic_only_when_an_operand_is_variant() {
        let module = parse_module(
            r#"
Sub Main()
    Dim v As Variant, vText As Variant, i As Integer, b As Byte, s As Single, d As Date
    i = 32767
    v = i
    Debug.Print VarType(v + 1), v + 1, VarType(2147483647 + v), 2147483647 + v
    vText = "32767"
    Debug.Print v = vText, v < vText, i = vText
    b = 255
    v = b
    Debug.Print VarType(v + b), v + b, VarType(v * b), v * b
    Debug.Print VarType(v + 2147483647)
    s = 2E38!
    v = s
    Debug.Print VarType(v * 2)
    d = #12/31/9999#
    v = d
    Debug.Print VarType(v + 1), v + 1
    Debug.Print VarType(DateValue(d) + 1), VarType(Year(d) * 4)
    On Error Resume Next
    Debug.Print i + 1
    Debug.Print Err.Number
    Err.Clear
    Debug.Print b + b
    Debug.Print Err.Number
    Err.Clear
    Debug.Print d + 1
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            [
                "3\t32768\t5\t2147516414",
                "False\tTrue\tTrue",
                "2\t510\t3\t65025",
                "5",
                "5",
                "5\t2958466",
                "5\t3",
                "6",
                "6",
                "6",
            ]
        );
    }

    #[test]
    fn preserves_utf16_surrogates_in_strings_slices_and_mid_assignment() {
        let module = parse_module(
            r#"
Sub Main()
    Dim high As String, low As String, text As String, fixed As String * 1, bytes As String
    Dim values(1 To 1) As String, instance As Holder
    high = ChrW(&HD83D&)
    low = ChrW(&HDE00&)
    Debug.Print AscW(high), AscW(low), Len(high), LenB(low), VarType(low)
    Debug.Print high & low, high + low, Left$("😀", 1) = high, Right$("😀", 1) = low
    Debug.Print AscW(high + "A"), Len("A" + low)
    fixed = "😀"
    Debug.Print AscW(fixed)
    text = "AB"
    Mid$(text, 1, 1) = high
    Mid(text, 2, 1) = low
    Debug.Print text
    bytes = "A"
    MidB$(bytes, 2, 1) = ChrW(&HD8&)
    Debug.Print AscW(bytes)
    values(1) = "X"
    MidB(values(1), 2, 1) = ChrW(&HD8&)
    Debug.Print AscW(values(1))
    Set instance = New Holder
    instance.Code = "Z"
    Mid(instance.Code, 1, 1) = low
    Debug.Print AscW(instance.Code), AscW(Trim$(" " & high & " "))
End Sub
"#,
        )
        .unwrap();
        let class = parse_module("Public Code As String").unwrap();
        let result = module
            .load_with_classes(&[("Holder", class)])
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "-10179\t-8704\t1\t2\t8",
                "😀\t😀\tTrue\tTrue",
                "-10179\t2",
                "-10179",
                "😀",
                "-10175",
                "-10152",
                "-8704\t-10179",
            ]
        );
    }

    #[test]
    fn converts_utf16_strings_and_dynamic_byte_arrays_in_both_directions() {
        let module = parse_module(
            r#"
Option Base 1
Sub Main()
    Dim binary() As Byte, text As String, fixedText As String * 3
    binary = "A日本😀"
    text = binary
    Debug.Print LBound(binary), UBound(binary), binary(0), binary(1), text
    fixedText = binary
    Debug.Print fixedText
    Erase binary
    text = binary
    Debug.Print Len(text)
    ReDim binary(1 To 3)
    binary(1) = 66
    binary(3) = 67
    Debug.Print CStr(binary)
    ReDim binary(0 To 1)
    binary(1) = 216
    Debug.Print AscW(CStr(binary))
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["0\t9\t65\t0\tA日本😀", "A日本", "0", "B", "-10240"],
        );
    }

    #[test]
    fn concatenates_variant_byte_arrays_with_their_original_string_bytes() {
        let output = parse_module(
            r#"
Sub Run()
    Dim binary() As Byte, odd() As Byte, tail() As Byte
    Dim matrix(0 To 1, 0 To 1) As Byte, numbers(0 To 1) As Integer
    Dim left As Variant, right As Variant
    binary = "日本"
    left = binary
    Debug.Print "<" & left & ">", VarType(Null & left), LenB(left & Null)
    ReDim odd(1 To 1)
    ReDim tail(4 To 4)
    odd(1) = 65
    left = odd
    right = tail
    Debug.Print left & right, LenB(left & ""), AscB(left & "")
    Erase binary
    left = binary
    Debug.Print "Before" & left, Len(left & Null)
    On Error Resume Next
    left = numbers
    Debug.Print left & "invalid"
    Debug.Print Err.Number
    Err.Clear
    right = matrix
    Debug.Print "invalid" & right
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            ["<日本>\t8\t4", "A\t1\t65", "Before\t0", "13", "13"]
        );
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn calculates_with_64_bit_integers_without_rounding_through_double() {
        let module = parse_module(
            r#"
Sub Main()
    Dim max As LongLong, p As LongPtr, n As Long
    Dim values(0) As LongLong
    max = 9223372036854775807^
    p = CLngPtr("9007199254740993")
    values(0) = &H8000000000000000^
    Debug.Print VarType(p), LenB(p), VarType(values)
    Debug.Print p - 9007199254740992^, p > 9007199254740992^
    Debug.Print p And 1, p Mod 2, max, values(0)
    Debug.Print CLng(100^), CLngLng(3.5)
    Debug.Print VarType(values(0) Mod -1^), values(0) Mod -1^
    On Error Resume Next
    Debug.Print values(0) \ -1^
    Debug.Print Err.Number
    Err.Clear
    Debug.Print values(0) Mod 0^
    Debug.Print Err.Number
    Err.Clear
    Debug.Print max + 1
    Debug.Print Err.Number
    Err.Clear
    n = p
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CLngLng("9223372036854775808")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            [
                "20\t8\t8212",
                "1\tTrue",
                "1\t1\t9223372036854775807\t-9223372036854775808",
                "100\t4",
                "20\t0",
                "6",
                "11",
                "6",
                "13",
                "6"
            ],
        );
    }

    #[test]
    fn matches_windows_excel_byte_and_single_results() {
        let module = parse_module(include_str!("../tests/fixtures/byte_single.bas")).unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("NumericSubtypeCheck", &[])
                .unwrap()
                .immediate_output,
            [
                "Byte\t17\t1",
                "Single\t4\t4",
                "8209\t8196",
                "2\t16777216\t4",
                "Byte\t253\tInteger\t-2",
                "17\t4\t5",
                "4\t5",
                "4\t-2",
                "6\t2",
                "0\t255",
                "0\t255",
            ]
        );
    }

    #[test]
    fn preserves_the_numeric_subtype_in_absolute_values_and_checks_overflow() {
        let module = parse_module(
            r#"
#If Abs(-2!) = 2 And Sgn(-1) = -1 Then
Sub Main()
    Dim minimum As Long, s As Single, d As Double
    Debug.Print VarType(Abs(CByte(17))), VarType(Abs(-2.5!)), Abs(-2.5!)
    Debug.Print VarType(Sgn(0)), Sgn(number:=-6), Sgn(10), IsNull(Abs(Null))
    minimum = -2147483647 - 1
    s = 2!
    d = 1E40
    On Error Resume Next
    Debug.Print Abs(minimum)
    Debug.Print Err.Number
    Err.Clear
    s = CSng(d)
    Debug.Print Err.Number, s
End Sub
#End If
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["17\t4\t2.5", "2\t-1\t1\tTrue", "6", "6\t2"],
        );
    }

    #[test]
    fn writes_err_properties_and_uses_them_for_raise_defaults() {
        let source = r#"
Sub Main()
    On Error Resume Next
    Err.Number = 42
    Err.Description = "details"
    Err.Source = "application"
    Err.HelpFile = "help.chm"
    Err.HelpContext = 17
    Debug.Print Err.Number, Err.Description, Err.Source, Err.HelpFile, Err.HelpContext
    Err.Raise 6
    Debug.Print Err.Number, Err.Description, Err.Source, Err.HelpFile, Err.HelpContext
    Err.Clear
    Debug.Print Err.Number, Len(Err.Description), Len(Err.Source), Err.HelpContext
    Err.Description = "stale"
    Error 6
    Debug.Print Err.Number, Err.Description
End Sub
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "42\tdetails\tapplication\thelp.chm\t17",
                "6\tdetails\tapplication\thelp.chm\t17",
                "0\t0\t0\t0",
                "6\tOverflow",
            ]
        );
    }

    #[test]
    fn error_statements_and_metadata_use_regional_vba_coercion() {
        struct French;
        impl Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let result = parse_module(
            r#"
Sub Main()
    On Error Resume Next
    Err.Number = "7,0"
    Err.HelpContext = "2,5"
    Err.Description = 1.5#
    Debug.Print Err, Err.HelpContext, Err.Description
    Err.Clear
    Err.Raise "11,0", Description:=1.25#, HelpContext:="4,5"
    Debug.Print Err.Number, Err.HelpContext, Err.Description
    Err.Clear
    Error "6,0"
    Debug.Print Err.Number, Err.Description
    Err.Clear
    Err.Raise "bad"
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Main", &[], &mut French)
        .unwrap();
        assert_eq!(
            result.immediate_output,
            ["7\t2\t1,5", "11\t4\t1,25", "6\tOverflow", "13"]
        );
    }

    #[test]
    fn runs_the_conditional_and_error_probe_used_in_windows_excel() {
        let result = parse_module(include_str!("../tests/fixtures/conditional_err.bas"))
            .unwrap()
            .load()
            .unwrap()
            .invoke("ConditionalAndErrCheck", &[])
            .unwrap();
        let platform = if cfg!(all(windows, target_pointer_width = "64")) {
            "COND=WIN64"
        } else {
            "COND=VBA7"
        };
        assert_eq!(
            result.immediate_output,
            [
                platform,
                "EXCLUDED=SET",
                "42|details|application|help.chm|17",
                "6|details|application|help.chm|17",
                "6|Overflow",
            ]
        );
    }

    #[test]
    fn iif_evaluates_both_branches_and_retains_the_selected_value_type() {
        let module = parse_module(
            r#"
Function Trace(ByVal text As String) As String
    Debug.Print text
    Trace = text
End Function

Sub Example()
    Debug.Print IIf(1, Trace("first"), Trace("second"))
    Debug.Print TypeName(VBA.IIf(expr:=False, falsepart:=12, truepart:="wrong"))
    On Error Resume Next
    Debug.Print IIf(True, 12, 1 / 0)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print IIf(True, 12)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Example", &[])
                .unwrap()
                .immediate_output,
            ["first", "second", "first", "Integer", "11", "449"]
        );
    }

    #[test]
    fn inputbox_binds_dialog_arguments_and_preserves_cancel_and_error_distinctions() {
        use super::{HostError, InputBoxRequest};

        #[derive(Default)]
        struct DialogHost(Vec<InputBoxRequest>);
        impl Host for DialogHost {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }

            fn input_box(&mut self, request: InputBoxRequest) -> Result<Option<String>, HostError> {
                let response = match request.prompt.as_str() {
                    "first\r\nsecond" => Ok(Some("x".repeat(300))),
                    "cancel" => Ok(None),
                    "pasted" => Ok(Some("first line\r\nsecond line".into())),
                    "empty" => Ok(Some(String::new())),
                    "denied" => Err(HostError::new(70, "Dialog was denied")),
                    other => panic!("Unexpected dialog prompt {other:?}"),
                };
                self.0.push(request);
                response
            }
        }

        let module = parse_module(r#"
Sub Run()
    Dim answer As String, cancelled As Variant
    answer = VBA.InputBox(Context:=7, Prompt:="first" & Chr(13) & Chr(10) & "second", HelpFile:="guide.hlp", Title:="Question", Default:=1.25@, XPos:="20,5", YPos:=-4.5)
    Debug.Print Len(answer), Left$(answer, 1), Right$(answer, 1)
    cancelled = InputBox("cancel")
    Debug.Print VarType(cancelled), Len(cancelled), Len(InputBox("empty"))
    answer = InputBox("pasted", , "seed", 40)
    Debug.Print answer
    On Error Resume Next
    answer = InputBox(Context:=8, Prompt:="invalid")
    Debug.Print Err.Number, answer
    answer = InputBox(Title:="missing prompt")
    Debug.Print Err.Number
    answer = InputBox("invalid", XPos:=2147483648#)
    Debug.Print Err.Number
    answer = InputBox("denied")
    Debug.Print Err.Number, Err.Description, answer
End Sub
Sub NoDialog()
    Dim answer As String
    answer = InputBox("unavailable")
End Sub
"#).unwrap();
        let mut host = DialogHost::default();
        let mut session = module.load().unwrap();
        let actual = session.invoke_with_host("Run", &[], &mut host).unwrap();
        assert_eq!(
            actual.immediate_output,
            [
                "254\tx\tx",
                "8\t0\t0",
                "first line",
                "5\tfirst line",
                "449",
                "6",
                "70\tDialog was denied\tfirst line"
            ]
        );
        assert_eq!(host.0.len(), 5);
        assert_eq!(
            host.0[0],
            InputBoxRequest {
                prompt: "first\r\nsecond".into(),
                title: Some("Question".into()),
                default_text: "1,25".into(),
                x_pos_twips: Some(20),
                y_pos_twips: Some(-4),
                help_file: Some("guide.hlp".into()),
                help_context: Some(7),
            }
        );
        assert_eq!(
            host.0[1],
            InputBoxRequest {
                prompt: "cancel".into(),
                title: None,
                default_text: String::new(),
                x_pos_twips: None,
                y_pos_twips: None,
                help_file: None,
                help_context: None,
            }
        );
        assert_eq!(host.0[3].title, None);
        assert_eq!(host.0[3].default_text, "seed");
        assert_eq!(host.0[3].x_pos_twips, Some(40));
        let error = session.invoke("NoDialog", &[]).unwrap_err();
        assert_eq!(error.number, 5);
        assert_eq!(error.message, "VBA InputBox is unavailable in this host");
    }

    #[test]
    fn qualified_randomize_shares_the_timer_and_existing_seed_state() {
        struct Clock;
        impl Host for Clock {
            fn local_clock(&self) -> (i32, f64) {
                (0, 246.75)
            }
        }
        let module = parse_module(
            r#"
Option Explicit
Private Sub OptionalSeed(Optional ByVal number As Variant)
    Randomize number
End Sub
Sub Main()
    Dim discard As Single, clockSeed As Single, numericSeed As Single
    discard = Rnd(-1)
    Randomize
    clockSeed = Rnd()
    discard = Rnd(-1)
    Randomize Empty
    Debug.Print clockSeed = Rnd()
    discard = Rnd(-1)
    Call VBA.Math.Randomize(Number:=Empty)
    Debug.Print clockSeed = VBA.Math.Rnd()
    discard = Rnd(-1)
    Call OptionalSeed
    Debug.Print clockSeed = Rnd()
    discard = Rnd(-1)
    Randomize 42.5
    numericSeed = Rnd()
    discard = Rnd(-1)
    Math.Randomize 42.5
    Debug.Print numericSeed = Math.Rnd()
    discard = Rnd(-1)
    VBA.Randomize Number:=42.5
    Debug.Print numericSeed = Rnd()
End Sub
Sub Invalid()
    Debug.Print VBA.Math.Randomize(42.5)
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(
            session
                .invoke_with_host("Main", &[], &mut Clock)
                .unwrap()
                .immediate_output,
            ["True", "True", "True", "True", "True"]
        );
        assert_eq!(session.invoke("Invalid", &[]).unwrap_err().number, 35);
    }

    #[test]
    fn qualified_vba_standard_modules_dispatch_only_their_own_routines() {
        use super::{HostError, MessageBoxRequest, MessageBoxResult};

        struct Dialog;
        impl Host for Dialog {
            fn message_box(
                &mut self,
                request: MessageBoxRequest,
            ) -> Result<MessageBoxResult, HostError> {
                assert_eq!(request.prompt, "Continue?");
                assert_eq!(request.style, 4);
                Ok(MessageBoxResult::Yes)
            }
        }
        let module = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim flows(0 To 1) As Double
    flows(0) = 10: flows(1) = 20
    Debug.Print VBA.Conversion.Hex$(255), Math.Round(2.5), VBA.Financial.PV(0.25, 2, 0, -100)
    Debug.Print VBA.Math.Abs(-3), TypeName(Conversion.CLng(2)), Information.IsError(VBA.Conversion.CVErr(2042))
    Debug.Print VBA.Information.VarType(Financial.NPV(0, flows)), VBA.FileSystem.FreeFile
    Debug.Print Interaction.IIf(True, "yes", "no"), VBA.Interaction.MsgBox(Buttons:=vbYesNo, Prompt:="Continue?")
End Sub
Sub Invalid()
    Debug.Print VBA.Financial.Len("not financial")
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(
            session
                .invoke_with_host("Main", &[], &mut Dialog)
                .unwrap()
                .immediate_output,
            ["FF\t2\t64", "3\tLong\tTrue", "5\t1", "yes\t6"]
        );
        let error = session.invoke("Invalid", &[]).unwrap_err();
        assert_eq!(error.number, 35);
        assert_eq!(error.message, "Unknown VBA Financial member len");
    }

    #[test]
    fn qualified_vba_datetime_routines_share_the_project_calendar() {
        struct Clock;
        impl Host for Clock {
            fn local_clock(&self) -> (i32, f64) {
                (45_000, 21_600.)
            }
            fn comparison_locale(&self) -> Option<&str> {
                Some("en-US")
            }
        }
        let module = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim d As Date
    VBA.DateTime.Calendar = VBA.VbCalendar.vbCalGreg
    Debug.Print CDbl(VBA.DateTime.Date), CDbl(DateTime.Now), DateTime.Timer
    d = VBA.DateTime.DateAdd(Date:=DateTime.DateSerial(2024, 2, 28), Interval:="d", Number:=1)
    Debug.Print DateTime.Day(d), VBA.DateTime.Weekday(d, VbDayOfWeek.vbMonday)
    Debug.Print VBA.Strings.MonthName(2, True) = MonthName(2, True)
    DateTime.Calendar = VbCalendar.vbCalHijri
    Debug.Print Calendar, VBA.Calendar, VBA.DateTime.Calendar, DateTime.Year(VBA.DateTime.DateSerial(1445, 9, 1))
    VBA.Calendar = vbCalGreg
    Debug.Print DateTime.Calendar, Year(d)
    On Error Resume Next
    VBA.DateTime.Calendar = 2
    Debug.Print Err.Number, DateTime.Calendar
End Sub
Sub Invalid()
    Debug.Print VBA.DateTime.MonthName(2, True)
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(
            session
                .invoke_with_host("Main", &[], &mut Clock)
                .unwrap()
                .immediate_output,
            [
                "45000\t45000.25\t21600",
                "29\t4",
                "True",
                "1\t1\t1\t1445",
                "0\t2024",
                "5\t0"
            ]
        );
        let error = session.invoke("Invalid", &[]).unwrap_err();
        assert_eq!(error.number, 35);
        assert_eq!(error.message, "Unknown VBA DateTime member monthname");
    }

    #[test]
    fn qualified_vba_strings_members_honor_named_arguments_types_and_shadowing() {
        let module = parse_module(
            r#"
Option Explicit
Option Compare Text

Sub Main()
    Dim number As Variant
    number = 1
    Debug.Print VBA.Strings.Left$(Length:=2, String:="abcd"), Strings.Replace("a.c", ".", "b")
    Debug.Print VBA.Strings.Join(Array("left", "right"), "|"), VBA.Strings.StrComp("Alpha", "alpha")
    Debug.Print VBA.Strings.Trim(" 1 ") = number, VBA.Strings.Trim$(" 1 ") = number
End Sub

Sub Invalid()
    Debug.Print VBA.Strings.Abs(-1)
End Sub

Sub Shadowed()
    Dim Strings As New LocalStrings
    Debug.Print Strings.Left$("abcd", 2), VBA.Strings.Left$("abcd", 2)
End Sub
"#,
        )
        .unwrap();
        let class = parse_module(
            "Public Function Left$(ByVal source As String, ByVal length As Long)\n  Left$ = \"shadowed \" & source\nEnd Function\n",
        )
        .unwrap();
        let mut session = module
            .load_with_classes(&[("LocalStrings", class.clone())])
            .unwrap();
        assert_eq!(
            session.invoke("Main", &[]).unwrap().immediate_output,
            ["ab\tabc", "left|right\t0", "False\tTrue"]
        );
        assert_eq!(
            session.invoke("Shadowed", &[]).unwrap().immediate_output,
            ["shadowed abcd\tab"]
        );
        let error = session.invoke("Invalid", &[]).unwrap_err();
        assert_eq!(error.number, 35);
        assert_eq!(error.message, "Unknown VBA Strings member abs");

        let factory = parse_module(
            r#"
Private Function Strings() As LocalStrings
    Set Strings = New LocalStrings
End Function
Sub Main()
    Debug.Print Strings.Left$("factory", 3), VBA.Strings.Left$("factory", 3)
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            factory
                .load_with_classes(&[("LocalStrings", class)])
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["shadowed factory\tfac"]
        );
    }

    #[test]
    fn msgbox_passes_dialog_flags_to_the_host_and_returns_the_selected_button() {
        use super::{HostError, MessageBoxRequest, MessageBoxResult};

        #[derive(Default)]
        struct DialogHost(Vec<MessageBoxRequest>);
        impl Host for DialogHost {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }

            fn message_box(
                &mut self,
                request: MessageBoxRequest,
            ) -> Result<MessageBoxResult, HostError> {
                let result = match request.prompt.as_str() {
                    "Proceed?\r\nConfirm." => Ok(MessageBoxResult::No),
                    "1,25" => Ok(MessageBoxResult::Ok),
                    "Basic" => Ok(MessageBoxResult::Ok),
                    "Cancel" => Ok(MessageBoxResult::Cancel),
                    "Denied" => Err(HostError::new(70, "Dialog was denied")),
                    other => panic!("Unexpected prompt {other:?}"),
                };
                self.0.push(request);
                result
            }
        }

        let module = parse_module(r#"
Option Explicit

Sub Run()
    Dim result As Variant
    result = VBA.MsgBox(Context:="17", Prompt:="Proceed?" & vbCrLf & "Confirm.", Title:="Confirm", HelpFile:="guide.hlp", Buttons:=VBA.vbYesNo Or vbCritical Or vbDefaultButton2 Or vbMsgBoxHelpButton Or vbMsgBoxRight)
    Debug.Print VarType(result), result = vbNo
    MsgBox 1.25@, , "Number"
    Call MsgBox("Basic")
    result = MsgBox("Cancel", vbOKCancel)
    Debug.Print result = vbCancel, vbYes, vbOK
    On Error Resume Next
    result = MsgBox(Title:="Missing")
    Debug.Print Err.Number
    result = MsgBox("Invalid", HelpFile:="guide.hlp")
    Debug.Print Err.Number
    result = MsgBox("Invalid", Context:=1)
    Debug.Print Err.Number
    result = MsgBox("Invalid", 2147483648#)
    Debug.Print Err.Number
    result = MsgBox(Null)
    Debug.Print Err.Number
    result = MsgBox("Denied")
    Debug.Print Err.Number, Err.Description
End Sub

Sub NoDialog()
    MsgBox "Unavailable"
End Sub
"#).unwrap();
        let mut session = module.load().unwrap();
        let mut host = DialogHost::default();
        let output = session.invoke_with_host("Run", &[], &mut host).unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "3\tTrue",
                "True\t6\t1",
                "449",
                "5",
                "5",
                "6",
                "94",
                "70\tDialog was denied"
            ]
        );
        assert_eq!(host.0.len(), 5);
        assert_eq!(
            host.0[0],
            MessageBoxRequest {
                prompt: "Proceed?\r\nConfirm.".into(),
                style: 4 | 16 | 256 | 16_384 | 524_288,
                title: Some("Confirm".into()),
                help_file: Some("guide.hlp".into()),
                help_context: Some(17),
            }
        );
        assert_eq!(host.0[1].title.as_deref(), Some("Number"));
        assert_eq!(
            host.0[2],
            MessageBoxRequest {
                prompt: "Basic".into(),
                style: 0,
                title: None,
                help_file: None,
                help_context: None,
            }
        );
        assert_eq!(host.0[3].style, 1);
        let error = session.invoke("NoDialog", &[]).unwrap_err();
        assert_eq!(error.number, 5);
        assert_eq!(error.message, "VBA MsgBox is unavailable in this host");
    }

    #[test]
    fn for_counters_require_writable_variable_bindings() {
        use super::{ConstantModule, ProjectConstants, parse_module_with_bindings};

        let project = ProjectConstants::from_modules(
            &[ConstantModule {
                name: "Shared",
                source: "Public Const ExternalCount As Long = 2\n",
                exports_constants: true,
                compiler_constants: &[],
            }],
            &[],
        );
        for source in [
            "Const item As Long = 1\nSub Run()\nFor item = 1 To 2\nNext\nEnd Sub",
            "Sub Run()\nConst item As Long = 1\nFor Each item In Array(1)\nNext\nEnd Sub",
            "Enum LocalItems\nItem = 1\nEnd Enum\nSub Run()\nFor item = 1 To 2\nNext\nEnd Sub",
            "Sub Run()\nFor vbMonday = 1 To 2\nNext\nEnd Sub",
            "Sub Run()\nFor ExternalCount = 1 To 2\nNext\nEnd Sub",
        ] {
            let error = parse_module_with_bindings(source, &[], &[], &project).unwrap_err();
            assert_eq!(error.message, "For control variable must be writable");
        }
        let shadowed = parse_module_with_bindings(
            r#"
Const item As Long = 1
Sub Run(ByVal item As Long)
    Dim vbMonday As Long, externalCount As Variant
    For item = 1 To 2
        For Each externalCount In Array(3, 5)
            vbMonday = vbMonday + item * externalCount
        Next
    Next
    Debug.Print vbMonday
End Sub
"#,
            &[],
            &[],
            &project,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[Value::Long(0)])
        .unwrap();
        assert_eq!(shadowed.immediate_output, ["24"]);
    }

    #[test]
    fn numeric_for_diagnoses_invalid_static_control_types_before_execution() {
        for (source, line) in [
            (
                "Dim item As String\nSub Run()\nFor item = 1 To 2\nNext item\nEnd Sub",
                3,
            ),
            (
                "Sub Run(ByVal item As Boolean)\nFor item = 1 To 2\nNext\nEnd Sub",
                2,
            ),
            ("DefBool I\nSub Run()\nFor item = 1 To 2\nNext\nEnd Sub", 3),
            ("Sub Run()\nFor item$ = 1 To 2\nNext\nEnd Sub", 2),
            (
                "Sub Run()\nIf False Then\nFor item = 1 To 2\nNext\nEnd If\nDim item As Object\nEnd Sub",
                3,
            ),
            (
                "Sub Run()\nDim item(1) As Long\nFor item = 1 To 2\nNext\nEnd Sub",
                3,
            ),
        ] {
            let error = parse_module(source).unwrap_err();
            assert_eq!(error.range.line, line);
            assert_eq!(
                error.message,
                "For control variable must be numeric or Variant"
            );
        }
        let result = parse_module(
            r#"
Dim item As String
Sub Run()
    Dim item As Long, spans As Variant, stamp As Date
    For item = 1 To 3
        spans = spans + item
    Next item
    For stamp = #12/29/1899 6:00 AM# To #12/29/1899 12:00 PM# Step -0.25
        Debug.Print CDbl(stamp)
    Next stamp
    Debug.Print spans
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(result.immediate_output, ["-1.25", "-1.5", "6"]);
    }

    #[test]
    fn for_each_diagnoses_invalid_static_control_types_before_execution() {
        for (source, line, array) in [
            (
                "Dim item As String\nSub Run(ByVal items As Collection)\nFor Each item In items\nNext item\nEnd Sub",
                3,
                false,
            ),
            (
                "Sub Run(ByVal item As Long, ByVal items As Collection)\nFor Each item In items\nNext item\nEnd Sub",
                2,
                false,
            ),
            (
                "Sub Run()\nIf False Then\nFor Each item In Array(1)\nNext item\nEnd If\nDim item As Long\nEnd Sub",
                3,
                false,
            ),
            (
                "Sub Run(ByRef items() As Long)\nDim item As Object\nFor Each item In (items)\nNext item\nEnd Sub",
                3,
                true,
            ),
            (
                "Sub Run()\nDim items(1) As String\nFor Each item& In items\nNext item&\nEnd Sub",
                3,
                true,
            ),
        ] {
            let error = parse_module(source).unwrap_err();
            assert_eq!(error.range.line, line);
            assert_eq!(
                error.message,
                if array {
                    "For Each control variable on arrays must be Variant"
                } else {
                    "For Each control variable must be Variant or Object"
                }
            );
        }
        let result = parse_module(
            r#"
Private item As Long
Sub Run()
    Dim item As Variant, items(1 To 2) As Long, objects As New Collection, member As Object
    items(1) = 40
    items(2) = 2
    For Each item In (items)
        Debug.Print item
    Next item
    objects.Add New Collection
    For Each member In objects
        Debug.Print TypeName(member)
    Next member
    On Error Resume Next
    For Each member In Array(1)
        Debug.Print "unexpected"
    Next member
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(result.immediate_output, ["40", "2", "Collection", "13"]);
    }

    #[test]
    fn nested_for_and_for_each_cannot_share_an_active_counter() {
        for (source, position) in [
            (
                "Sub Run()\nDim count As Long\nFor count = 1 To 2\nFor COUNT& = 1 To 2\nNext COUNT&\nNext count\nEnd Sub",
                (4, 5),
            ),
            (
                "Sub Run()\nFor count = 1 To 2\nIf True Then\nFor Each CoUnT In Array(1, 2)\nNext CoUnT\nEnd If\nNext count\nEnd Sub",
                (4, 10),
            ),
            (
                "Sub Run()\nFor Each item In Array(1, 2)\nDo\nFor ITEm = 1 To 2\nNext ITEm\nLoop Until True\nNext item\nEnd Sub",
                (4, 5),
            ),
        ] {
            let error = parse_module(source).unwrap_err();
            assert_eq!(error.message, "For control variable already in use");
            assert_eq!((error.range.line, error.range.column), position);
        }
        let results = parse_module(
            r#"
Sub Run()
    For counter = 1 To 1
        For Each item In Array(5)
            Do
                Debug.Print counter, item
                Exit Do
            Loop
        Next item, counter
    For Counter = 2 To 2
        Debug.Print counter
    Next
    For Each ITEM In Array(8)
        Debug.Print item
    Next
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(results.immediate_output, ["1\t5", "2", "8"]);
    }

    #[test]
    fn for_next_preserves_exact_bounds_and_evaluates_all_operands_before_validation() {
        struct French;
        impl Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let source = r#"
Private marks As String
Private Function Mark(ByVal label As String, ByVal value As Variant) As Variant
    marks = marks & label
    Mark = value
End Function
Sub Run()
    Dim cash As Currency, iterations As Long, wide As Variant, floating As Double
#If TestLongLong Then
    Dim exact As LongLong
    For exact = 9007199254740993^ To 9007199254740992^
        Debug.Print "should not enter"
        Exit For
    Next exact
    Debug.Print exact
    For exact = 9007199254740993^ To 9007199254740995^
        Debug.Print exact
    Next exact
#End If
    For cash = CCur("900000000000000,0001") To CCur("900000000000000,0003") Step 0.0001@
        iterations = iterations + 1
        If iterations > 4 Then Exit For
    Next cash
    Debug.Print iterations, CStr(cash)
    For wide = 32767 To 32768
        Debug.Print wide, VarType(wide)
    Next wide
    Debug.Print wide, VarType(wide)
    For floating = "1,25" To "1,5" Step "0,25"
        Debug.Print CStr(floating)
    Next floating
    On Error Resume Next
    For floating = Mark("S", 1) To Mark("E", "invalid") Step Mark("T", 1)
        Debug.Print "should not enter"
    Next floating
    Debug.Print Err.Number, marks
End Sub
"#;
        let actual = crate::parse_module_with_constants(
            source,
            &[(
                "testlonglong".into(),
                i16::from(cfg!(target_pointer_width = "64")),
            )],
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut French)
        .unwrap()
        .immediate_output;
        let mut expected = Vec::new();
        if cfg!(target_pointer_width = "64") {
            expected.extend([
                "9007199254740993",
                "9007199254740993",
                "9007199254740994",
                "9007199254740995",
            ]);
        }
        expected.extend([
            "3\t900000000000000,0004",
            "32767\t2",
            "32768\t3",
            "32769\t3",
            "1,25",
            "1,5",
            "13\tSET",
        ]);
        assert_eq!(actual, expected);
    }

    #[test]
    fn array_captures_object_references_without_reading_default_members() {
        const RANGE: crate::ObjectHandle = crate::ObjectHandle(1);
        struct RangeHost;
        impl Host for RangeHost {
            fn global(
                &mut self,
                name: &str,
                _: &[Value],
            ) -> Result<Option<Value>, crate::HostError> {
                Ok((name == "testrange").then_some(Value::Object(RANGE)))
            }

            fn member(
                &mut self,
                _: crate::ObjectHandle,
                name: &str,
                _: &[Value],
            ) -> Result<Option<Value>, crate::HostError> {
                panic!("Array must not read the host member {name}");
            }
        }
        let class = parse_module(
            r#"
Private count As Long
Public Property Get Data() As Long
Attribute Data.VB_UserMemId = 0
    count = count + 1
    Data = 42
End Property
Public Property Get Reads() As Long
    Reads = count
End Property
"#,
        )
        .unwrap();
        let result = parse_module(r#"
Option Base 1
Sub Run()
    Dim original As Probe, retained As Probe, contents As Variant, qualified As Variant, number As Long
    Set original = New Probe
    contents = Array(original, Nothing, New Probe, 17, Array(99), TestRange())
    Set retained = contents(1)
    Debug.Print LBound(contents), UBound(contents), retained Is original, retained.Reads
    Debug.Print IsObject(contents(2)), contents(2) Is Nothing, IsObject(contents(3)), contents(4), contents(5)(1)
    Debug.Print contents(6) Is TestRange()
    qualified = VBA.Array(original, original.Data)
    Debug.Print LBound(qualified), qualified(0) Is original, qualified(1), original.Reads
    Set original = Nothing
    Set retained = Nothing
    Set retained = contents(1)
    number = retained
    Debug.Print number, retained.Reads
End Sub
"#)
        .unwrap()
        .load_with_classes(&[("Probe", class)])
        .unwrap()
        .invoke_with_host("Run", &[], &mut RangeHost)
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "1\t6\tTrue\t0",
                "True\tTrue\tTrue\t17\t99",
                "True",
                "0\tTrue\t42\t1",
                "42\t2"
            ]
        );
    }

    #[test]
    fn branches_to_numbered_and_named_labels_with_on_goto_and_on_gosub() {
        let module = parse_module(
            r#"
Sub Example(ByVal selector)
    On Error Resume Next
    On selector GoSub 100, Second
    Debug.Print Err.Number
    On selector GoTo 100, Done
    Debug.Print Err.Number
    Exit Sub
100 Debug.Print "first"
    Return
Second:
    Debug.Print "second"
    Return
Done:
    Debug.Print "done"
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        for (selector, expected) in [
            (Value::Double(1.5), vec!["second", "0", "done"]),
            (Value::Integer(0), vec!["0", "0"]),
            (Value::Integer(255), vec!["0", "0"]),
            (Value::Integer(256), vec!["5", "5"]),
            (Value::Integer(-1), vec!["5", "5"]),
            (Value::Long(32768), vec!["6", "6"]),
            (Value::Text("x".to_owned()), vec!["13", "13"]),
        ] {
            assert_eq!(
                session
                    .invoke("Example", &[selector])
                    .unwrap()
                    .immediate_output,
                expected
            );
        }

        assert!(parse_module("Sub Invalid()\nOn 0 GoTo Missing\nEnd Sub").is_err());
    }

    #[test]
    fn runs_vba_with_unicode_line_terminators_and_continuations() {
        let program = concat!(
            "#If True Then\u{2028}",
            "Sub Run()\u{2029}",
            "    Rem skip only this line\u{2028}",
            "    Debug.Print 4 + _\u{2029}",
            "        3 ' stop at the separator\u{2028}",
            "    Debug.Print Day(#1/2/2024#)\r\n",
            "End Sub\u{2029}",
            "#End If",
        );
        let output = parse_module(program)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Run", &[])
            .unwrap();
        assert_eq!(output.immediate_output, ["7", "2"]);
    }

    #[test]
    fn preprocesses_conditional_blocks_and_keeps_code_offsets() {
        let source = r#"
#Const Target = "STABLE"
#If False Then
  #Const Offset = 3
  This is not runnable VBA
  #If True Then
    Invalid names inside an excluded block
  #EndIf
#ElseIf Target = "stable" And UndefinedFlag = Empty Then
  Sub Main()
    #If VBA7 And (Nothing Is Nothing) And (Offset + _
                     Len("ok") = 5) Then
      Debug.Print "selected"
    #Else
      Debug.Print "unexpected"
    #End If
  End Sub
#Else
  Sub Main()
    Debug.Print "unexpected"
  End Sub
#End If
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(result.immediate_output, ["selected"]);

        let malformed = "#If False Then\nBad source\n#Else\nSub Main()\nDim\nEnd Sub\n#End If";
        assert_eq!(parse_module(malformed).unwrap_err().range.line, 5);
    }

    #[test]
    fn rejects_malformed_directives_and_keeps_compiler_constants_separate() {
        for source in [
            "#Else",
            "#If 1 Then",
            "#If True Then\n#Else\n#ElseIf False Then\n#End If",
            "#If True Then\n#ElseIf 1 / 0 Then\n#End If",
            "#Const VBA7 = False",
            "#Const debug = True\n#If False Then\n#Const DEBUG = False\n#End If",
            "#If True Then trailing\n#End If",
        ] {
            assert!(parse_module(source).is_err(), "{source}");
        }

        let source =
            "#Const DEBUGMODE = 1\nOption Explicit\nSub Main()\nDebug.Print DEBUGMODE\nEnd Sub";
        let error = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap_err();
        assert_eq!(error.number, 35);
    }

    #[test]
    fn open_input_accepts_explicit_read_and_shared_with_the_same_host_gate() {
        struct TestInput;
        impl Host for TestInput {
            fn open_sequential_input(
                &mut self,
                path: &str,
            ) -> Result<crate::SequentialInput, crate::HostError> {
                assert_eq!(path, "data");
                Ok(crate::SequentialInput {
                    reader: Box::new(std::io::Cursor::new(b"test line\r\n")),
                    length: 11,
                })
            }
        }

        let source = r#"
Sub Run()
    Dim item As String
    Open "data" For Input Access Read Shared As #256
    Line Input #256, item
    Debug.Print item
    Close #256
    Open "data" For Input Shared As 511
    Debug.Print LOF(511)
    Close 511
    Open "data" For Input Access Read As #1
    Debug.Print Seek(1)
    Close #1
End Sub
"#;
        let mut session = parse_module(source).unwrap().load().unwrap();
        let result = session
            .invoke_with_host("Run", &[], &mut TestInput)
            .unwrap();
        assert_eq!(result.immediate_output, ["test line", "11", "1"]);
        assert_eq!(session.invoke("Run", &[]).unwrap_err().number, 70);

        for (clause, message) in [
            ("Access Write", "Open For Input only supports Access Read"),
            (
                "Access Read Write",
                "Open For Input only supports Access Read",
            ),
            ("Lock Read", "Open For Input lock modes are not supported"),
            (
                "Access Read Lock Write",
                "Open For Input lock modes are not supported",
            ),
            (
                "Lock Read Write",
                "Open For Input lock modes are not supported",
            ),
        ] {
            let source = format!("Sub Run()\n    Open \"data\" For Input {clause} As #1\nEnd Sub");
            let diagnostic = parse_module(&source).unwrap_err();
            assert_eq!(diagnostic.message, message);
        }
    }

    #[test]
    fn filelen_keeps_the_opening_snapshot_while_lof_reports_live_size() {
        use std::cell::RefCell;
        use std::io::{self, BufReader, Cursor, Read, Seek, SeekFrom};
        use std::rc::Rc;

        struct SharedFile {
            bytes: Rc<RefCell<Vec<u8>>>,
            position: u64,
        }

        impl Read for SharedFile {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                let content = self.bytes.borrow();
                let mut reader = Cursor::new(content.as_slice());
                reader.set_position(self.position);
                let count = reader.read(buffer)?;
                self.position = reader.position();
                Ok(count)
            }
        }

        impl Seek for SharedFile {
            fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
                let content = self.bytes.borrow();
                let mut reader = Cursor::new(content.as_slice());
                reader.set_position(self.position);
                self.position = reader.seek(from)?;
                Ok(self.position)
            }
        }

        #[derive(Default)]
        struct ChangingFile {
            opens: usize,
            records: Rc<RefCell<Vec<u8>>>,
        }
        impl Host for ChangingFile {
            fn open_sequential_input(
                &mut self,
                path: &str,
            ) -> Result<crate::SequentialInput, crate::HostError> {
                if path == "blocked" {
                    return Err(crate::HostError::new(70, "Permission denied"));
                }
                self.opens += 1;
                let bytes = if path == "records" {
                    self.records.borrow_mut().resize(self.opens, b'x');
                    Rc::clone(&self.records)
                } else {
                    if path == "other" {
                        self.records.borrow_mut().extend_from_slice(b"yyy");
                    }
                    Rc::new(RefCell::new(vec![b'z'; self.opens]))
                };
                Ok(crate::SequentialInput {
                    reader: Box::new(BufReader::new(SharedFile { bytes, position: 0 })),
                    length: if path == "large" {
                        u32::MAX
                    } else {
                        self.opens as u32
                    },
                })
            }
        }

        let source = r#"
Sub Run()
    Dim size As Long
    Debug.Print FileLen(PathName:="records")
    Open "records" For Input As #1
    Debug.Print FileLen("records"), LOF(1), Seek(1)
    Debug.Print Input(1, #1), Seek(1)
    Debug.Print FileLen("other"), FileLen("records"), LOF(1), Seek(1)
    Debug.Print Input(4, #1), Seek(1)
    Close #1
    Debug.Print FileLen("records")
    On Error Resume Next
    size = FileLen("blocked")
    Debug.Print Err.Number
    size = FileLen("large")
    Debug.Print Err.Number
End Sub
"#;
        let mut host = ChangingFile::default();
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke_with_host("Run", &[], &mut host)
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "1",
                "2\t2\t1",
                "x\t2",
                "3\t2\t5\t2",
                "xyyy\t6",
                "4",
                "70",
                "6"
            ]
        );
        assert_eq!(host.opens, 5);
    }

    #[test]
    fn file_datetime_uses_host_metadata_and_returns_a_date() {
        use std::time::{Duration, SystemTime};

        use super::HostError;

        struct Metadata;
        impl Host for Metadata {
            fn file_modified_time(&mut self, path: &str) -> Result<SystemTime, HostError> {
                let seconds = match path {
                    "first" => 1_000_000,
                    "second" => 998_200,
                    _ => return Err(HostError::new(53, "File not found")),
                };
                Ok(SystemTime::UNIX_EPOCH - Duration::from_secs(seconds))
            }
        }
        let module = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim first As Date, second As Date
    first = VBA.FileSystem.FileDateTime(PathName:="first")
    second = FileDateTime("second")
    Debug.Print VarType(first), Year(first), DateDiff("s", first, second)
    On Error Resume Next
    second = FileDateTime("missing")
    Debug.Print Err.Number, DateDiff("s", first, second)
End Sub
Sub Denied()
    Debug.Print FileDateTime("first")
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(
            session
                .invoke_with_host("Main", &[], &mut Metadata)
                .unwrap()
                .immediate_output,
            ["7\t1969\t1800", "53\t1800"]
        );
        assert_eq!(session.invoke("Denied", &[]).unwrap_err().number, 70);
    }

    #[test]
    fn file_attr_returns_long_input_mode_without_reopening_or_reading_the_file() {
        #[derive(Default)]
        struct Buffered(usize);
        impl Host for Buffered {
            fn open_sequential_input(
                &mut self,
                path: &str,
            ) -> Result<crate::SequentialInput, crate::HostError> {
                assert_eq!(path, "records");
                self.0 += 1;
                Ok(crate::SequentialInput {
                    length: 2,
                    reader: Box::new(std::io::Cursor::new(b"ab")),
                })
            }
        }

        let mut host = Buffered::default();
        let result = parse_module(
            r#"
Sub Run()
    Dim mode As Variant
    Open "records" For Input As #511
    mode = VBA.FileAttr(ReturnType:="1", FileNumber:=511)
    Debug.Print mode, VarType(mode), Seek(511)
    Debug.Print VBA.FileSystem.FileAttr(511), FileSystem.FileAttr(FileNumber:=511)
    Debug.Print Input$(1, 511), FileAttr(511, 1), Seek(511)
    On Error Resume Next
    mode = FileAttr(511, 2)
    Debug.Print Err.Number, mode, Seek(511)
    mode = FileAttr(511, 0)
    Debug.Print Err.Number
    mode = FileAttr(ReturnType:=1)
    Debug.Print Err.Number
    mode = FileAttr(512, 1)
    Debug.Print Err.Number
    mode = FileAttr("bad", 1)
    Debug.Print Err.Number
    Close #511
    mode = FileAttr(511, 1)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut host)
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "1\t3\t1", "1\t1", "a\t1\t2", "5\t1\t2", "5", "449", "52", "52", "52"
            ]
        );
        assert_eq!(host.0, 1);
    }

    #[test]
    fn seek_and_loc_share_the_logical_position_of_buffered_sequential_input() {
        struct Buffered;
        impl Host for Buffered {
            fn open_sequential_input(
                &mut self,
                _: &str,
            ) -> Result<crate::SequentialInput, crate::HostError> {
                let mut data = vec![b'x'; 126];
                data.extend_from_slice(b"\r\nsecond,4\r\n");
                Ok(crate::SequentialInput {
                    length: data.len() as u32,
                    reader: Box::new(std::io::BufReader::new(std::io::Cursor::new(data))),
                })
            }
        }

        let result = parse_module(
            r#"
Sub Run()
    Dim item As String, count As Long
    Open "records" For Input As #1
    Debug.Print EOF(1), Seek(1), Loc(1), VarType(Seek(1)), VarType(Loc(1)), LOF(1)
    Line Input #1, item
    Debug.Print Len(item), Seek(1), Loc(1)
    Seek #1, 127: Seek #1, 128
    Debug.Print Seek(1), Loc(1), AscB(InputB(1, #1)), Seek(1), Loc(1)
    Seek 1, 129
    Input #1, item, count
    Debug.Print item, count
    Seek #1, 2147483647
    Debug.Print Seek(1), Loc(1), EOF(1), LOF(1)
    On Error Resume Next
    item = Input(1, 1)
    Debug.Print Err.Number, Seek(1)
    Seek #1, 0
    Debug.Print Err.Number, Seek(1)
    Seek #1, 2147483648#
    Debug.Print Err.Number, Seek(1)
    Seek #1, 2.5
    Debug.Print Seek(1), Input(1, 1), Seek(1)
    Close #1
    count = Loc(1)
    Debug.Print Err.Number
    Seek #2, 0
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut Buffered)
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "False\t1\t0\t3\t3\t138",
                "126\t129\t1",
                "128\t0\t10\t129\t1",
                "second\t4",
                "2147483647\t16777215\tTrue\t138",
                "62\t2147483647",
                "5\t2147483647",
                "6\t2147483647",
                "2\tx\t3",
                "52",
                "52",
            ]
        );
    }

    #[test]
    fn input_statement_reads_write_fields_and_keeps_assignments_before_eof() {
        struct Fields;
        impl Host for Fields {
            fn ansi_code_page(&self) -> u16 {
                1252
            }

            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }

            fn open_sequential_input(
                &mut self,
                _: &str,
            ) -> Result<crate::SequentialInput, crate::HostError> {
                let data: &[u8] = b"\"caf\xe9,b\",42.5,#TRUE#,#2024-02-29 06:30:00#,#ERROR 2042#,#NULL#,,12345678901234,\"words\"\r\n\"one\"\"two\",7,9,\"unterminated";
                Ok(crate::SequentialInput {
                    reader: Box::new(std::io::Cursor::new(data)),
                    length: data.len() as u32,
                })
            }
        }

        let source = r#"
Sub Run()
    Dim item As String, raw As String, price As Currency, active As Boolean
    Dim stamp As Date, taggedError As Variant, absent As Variant, gap As Variant
    Dim wide As Double, zero As Long, values(1 To 2) As Long
    Open "records" For Input As #1
    Input #1, item, price, active, stamp, taggedError, absent, gap, wide, zero
    Debug.Print item, price, active, Year(stamp), Month(stamp), Day(stamp), Hour(stamp), Minute(stamp)
    Debug.Print IsError(taggedError), CInt(taggedError), IsNull(absent), IsEmpty(gap), wide, zero
    Input #1, item, other
    Debug.Print item, other
    raw = "original"
    On Error Resume Next
    Input #1, values(2), values(2), raw
    Debug.Print Err.Number, values(2), raw, EOF(1)
    Close #1
End Sub
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke_with_host("Run", &[], &mut Fields)
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "café,b\t42.5\tTrue\t2024\t2\t29\t6\t30",
                "True\t2042\tTrue\tTrue\t12345678901234\t0",
                "one\ttwo",
                "62\t9\toriginal\tTrue",
            ]
        );
        let malformed = parse_module("Sub Run()\n    Input #1, \"literal\"\nEnd Sub").unwrap_err();
        assert_eq!(malformed.message, "Input # requires a variable target");
    }

    #[test]
    fn input_reads_exact_character_or_byte_counts_from_a_sequential_file() {
        struct JapaneseInput;
        impl Host for JapaneseInput {
            fn ansi_code_page(&self) -> u16 {
                932
            }

            fn open_sequential_input(
                &mut self,
                path: &str,
            ) -> Result<crate::SequentialInput, crate::HostError> {
                let bytes: &[u8] = match path {
                    "dbcs" => b"\x82\xa0, \x82\xa2\r\n",
                    "truncated-character" => b"\x82",
                    _ => return Err(crate::HostError::new(53, "File not found")),
                };
                Ok(crate::SequentialInput {
                    reader: Box::new(std::io::Cursor::new(bytes)),
                    length: bytes.len() as u32,
                })
            }
        }

        let module = parse_module(
            r#"
Sub Run()
    Dim raw As String, eol As String, channel As Integer
    channel = FreeFile
    Open "dbcs" For Input As #channel
    Debug.Print Input$(2, #channel), Len(Input(0, channel))
    raw = InputB$(1, #channel)
    Debug.Print LenB(raw), AscB(raw), VBA.Input(1, #channel)
    eol = Input(2, #channel)
    Debug.Print Len(eol), AscW(Left$(eol, 1)), AscW(Right$(eol, 1)), EOF(channel)
    Close #channel: Open "dbcs" For Input As #channel
    raw = InputB(3, #channel)
    Debug.Print LenB(raw), AscB(raw), AscB(MidB(raw, 2, 1)), AscB(MidB(raw, 3, 1))
    On Error Resume Next
    Debug.Print Input$(6, #channel)
    Debug.Print Err.Number, EOF(channel)
    Err.Clear
    Debug.Print Input$(-1, channel)
    Debug.Print Err.Number
    Err.Clear
    Close #channel: Open "truncated-character" For Input As #channel
    Debug.Print Input$(1, channel)
    Debug.Print Err.Number
    Close #channel
End Sub
"#,
        )
        .unwrap();
        let result = module
            .load()
            .unwrap()
            .invoke_with_host("Run", &[], &mut JapaneseInput)
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "あ,\t0",
                "1\t32\tい",
                "2\t13\t10\tTrue",
                "3\t130\t160\t44",
                "62\tTrue",
                "5",
                "62",
            ]
        );
    }

    #[test]
    fn sequential_files_track_numbers_and_read_ansi_lines_across_invocations() {
        struct Inputs;
        impl Host for Inputs {
            fn ansi_code_page(&self) -> u16 {
                1252
            }

            fn open_sequential_input(
                &mut self,
                path: &str,
            ) -> Result<crate::SequentialInput, crate::HostError> {
                let bytes: &[u8] = match path {
                    "export" => b"\xe9\r\n\rLast",
                    "empty" => b"",
                    _ => return Err(crate::HostError::new(53, "File not found")),
                };
                Ok(crate::SequentialInput {
                    reader: Box::new(std::io::Cursor::new(bytes)),
                    length: bytes.len() as u32,
                })
            }
        }

        let module = parse_module(
            r#"
Sub OpenFiles()
    Open "export" For Input As #FreeFile
    Open "export" For Input As #FreeFile()
    Open "empty" For Input As #FreeFile(rangenumber:=1)
    Debug.Print FreeFile, FreeFile(1), LOF(1), EOF(1), EOF(256)
End Sub
Sub ReadFiles()
    Dim row As String
    Line Input #1, row
    Debug.Print row
    Line Input #1, row
    Debug.Print Len(row)
    Line Input #1, row
    Debug.Print row, EOF(1), EOF(2)
    On Error Resume Next
    Line Input #1, row
    Debug.Print Err.Number, row
    Err.Clear
    Open "missing" For Input As #1
    Debug.Print Err.Number
    Err.Clear
    Close #1, #2
    Debug.Print FreeFile()
    Open "missing" For Input As #1
    Debug.Print Err.Number, FreeFile()
    Err.Clear
    Debug.Print EOF("invalid")
    Debug.Print Err.Number
    Reset
    Debug.Print FreeFile(1)
End Sub
Sub FillLowRange()
    Dim channel As Integer
    For channel = 1 To 255
        Open "empty" For Input As #channel
    Next
    On Error Resume Next
    Debug.Print FreeFile()
    Debug.Print Err.Number, FreeFile(1)
    Close
End Sub
Sub CheckPermission()
    Open "export" For Input As #1
End Sub
Sub InlineFileOperations()
    Open "empty" For Input As #1: Open "empty" For Input As #2
    If True Then Close #1, #2
    Debug.Print FreeFile, Year(#1/2/2025#)
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(
            session
                .invoke_with_host("OpenFiles", &[], &mut Inputs)
                .unwrap()
                .immediate_output,
            ["3\t257\t8\tFalse\tTrue"]
        );
        assert_eq!(
            session
                .invoke_with_host("ReadFiles", &[], &mut Inputs)
                .unwrap()
                .immediate_output,
            [
                "é",
                "0",
                "Last\tTrue\tFalse",
                "62\tLast",
                "55",
                "1",
                "53\t1",
                "52",
                "256"
            ]
        );
        assert_eq!(
            session
                .invoke_with_host("FillLowRange", &[], &mut Inputs)
                .unwrap()
                .immediate_output,
            ["67\t256"]
        );
        assert_eq!(
            session.invoke("CheckPermission", &[]).unwrap_err().number,
            70
        );
        assert_eq!(
            session
                .invoke_with_host("InlineFileOperations", &[], &mut Inputs)
                .unwrap()
                .immediate_output,
            ["1\t2025"]
        );
    }

    #[test]
    fn rejects_positional_arguments_after_named_arguments_when_parsing_calls() {
        for call in [
            "Probe first:=1, 2",
            "Probe first:=1,",
            "Call Probe(first:=1, 2)",
            "Debug.Print Probe(first:=1,)",
            "receiver.Value(first:=1, , 3) = 4",
        ] {
            let source = format!("Sub Run()\n    {call}\nEnd Sub");
            let error = parse_module(&source).unwrap_err();
            assert_eq!(error.range.line, 2, "{call}");
            assert_eq!(error.message, "Positional argument after named argument");
        }
        assert!(parse_module("Sub Run()\nProbe 1, , last:=3\nEnd Sub").is_ok());
    }

    #[test]
    fn paramarrays_bind_positional_omissions_and_reject_named_arguments() {
        let class = parse_module(
            r#"
Public Property Let Value(ByVal first As Long, ParamArray notNamed() As Variant, ByVal assigned As Long)
    Debug.Print first, IsMissing(notNamed(0)), notNamed(1), assigned
End Property
"#,
        )
        .unwrap();
        let module = parse_module(
            r#"
Sub Run()
    Dim receiver As New Store
    Gather 1, , 3
    receiver.Value(1, , 2) = 8
    On Error Resume Next
    Gather first:=1
    Debug.Print Err.Number
    Err.Clear
    Gather 1, extras:=3
    Debug.Print Err.Number
    Err.Clear
    receiver.Value(first:=1) = 8
    Debug.Print Err.Number
    Err.Clear
    receiver.Value(1, notNamed:=2) = 8
    Debug.Print Err.Number
End Sub
Sub Gather(ByVal first As Long, ParamArray extras() As Variant)
    Debug.Print first, LBound(extras), UBound(extras), IsMissing(extras(0)), extras(1)
End Sub
"#,
        )
        .unwrap();
        let result = module
            .load_with_classes(&[("Store", class)])
            .unwrap()
            .invoke("Run", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "1\t0\t1\tTrue\t3",
                "1\tTrue\t2\t8",
                "448",
                "448",
                "448",
                "448"
            ]
        );
    }

    #[test]
    fn binds_variadic_arguments_at_zero_and_keeps_caller_aliases() {
        let source = r#"
Option Base 1
Sub Main()
    Dim counter As Long
    counter = 10
    Gather "empty"
    Gather "pair", counter, (counter)
    Debug.Print counter
End Sub
Sub Gather(ByVal label As String, ParamArray items() As Variant)
    Debug.Print label, LBound(items), UBound(items)
    If UBound(items) < 0 Then Exit Sub
    items(0) = items(0) + 5
    Bump items(0)
    Debug.Print items(0), items(1)
End Sub
Sub Bump(ByRef value As Long)
    value = value + 1
End Sub
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            ["empty\t0\t-1", "pair\t0\t1", "16\t10", "16"]
        );
        assert!(parse_module("Sub Invalid(ParamArray values() As Long)\nEnd Sub").is_err());
        assert!(parse_module("Sub Invalid(Optional value, ParamArray rest())\nEnd Sub").is_err());
    }

    #[test]
    fn resolves_qualified_and_unqualified_vba_enumeration_members() {
        let source = r#"
Option Explicit
Private Enum Status
    Pending
    Started = 10
    Finished
End Enum
Enum Color
    Unknown = -2
    Blue
End Enum
Const LastStatus As Long = Status.Finished
Sub Main()
    Dim result As Status
    result = ReadStatus()
    Debug.Print Pending, result, Color.Blue, VarType(result), LastStatus
End Sub
Function ReadStatus(Optional ByVal value As Status = Finished) As Status
    ReadStatus = value
End Function
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(result.immediate_output, ["0\t11\t-1\t3\t11"]);
        assert!(parse_module("Enum St\nHigh = 2147483647\nTooHigh\nEnd Enum").is_err());
    }

    #[test]
    fn static_functions_keep_declared_locals_and_arrays_across_calls() {
        let source = r#"
Sub Main()
    Debug.Print Total(2), Total(5)
End Sub
Private Static Function Total(ByVal amount As Long) As Long
    Dim values(0 To 1) As Long
    Dim count As Long
    count = count + 1
    values(1) = values(1) + amount
    Total = values(1) * 10 + count
End Function
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(result.immediate_output, ["21\t72"]);
    }

    #[test]
    fn returns_typed_arrays_and_reads_nested_array_expressions() {
        let source = r#"
Sub Main()
    Dim values() As Long
    values = TwoValues()
    Debug.Print values(2), TwoValues()(3)
    Debug.Print Array(Array("one"), Array("two"))(1)(0)
End Sub
Function TwoValues() As Long()
    Dim data(2 To 3) As Long
    data(2) = 17
    data(3) = 31
    TwoValues = data
End Function
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(result.immediate_output, ["17\t31", "two"]);
    }

    #[test]
    fn carries_variant_error_codes_without_implicitly_converting_them() {
        struct French;
        impl crate::Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let source = r#"
Sub Main()
    Dim result As Variant, number As Long
    result = CVErr(2042)
    Debug.Print IsError(result), TypeName(result), VarType(result), CLng(result)
    Debug.Print result = CVErr(2042), result < CVErr(2043), CLng(CVErr(65535))
    Debug.Print VarType(VBA.CVErr(ErrorNumber:=result)), CLng(CVErr(result))
    Debug.Print CLng(CVErr("2,5")), CLng(CVErr(Empty))
    On Error Resume Next
    number = result
    Debug.Print Err.Number
    Err.Clear
    result = CVErr(65536)
    Debug.Print Err.Number
    Err.Clear
    result = CVErr(-1)
    Debug.Print Err.Number
End Sub
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke_with_host("Main", &[], &mut French)
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "True\tError\t10\t2042",
                "True\tTrue\t65535",
                "10\t2042",
                "2\t0",
                "13",
                "5",
                "5",
            ]
        );
    }

    #[test]
    fn pads_and_truncates_fixed_length_strings_in_utf16_units() {
        let source = r#"
Const Width = 3
Sub Main()
    Dim fixed As String * Width
    Debug.Print Len(fixed), LenB(fixed), AscW(fixed)
    fixed = "x"
    Debug.Print "[" & fixed & "]"
    fixed = "abcdef"
    Debug.Print "[" & fixed & "]"
    fixed = "😀"
    Debug.Print Len(fixed), "[" & fixed & "]"
End Sub
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            ["3\t6\t0", "[x  ]", "[abc]", "3\t[😀 ]"]
        );
        assert!(parse_module("Dim var As String * 0").is_err());
        assert!(parse_module("Dim var As String * 65527").is_err());
    }

    #[test]
    fn option_compare_uses_the_module_and_host_locale() {
        struct Turkish;
        impl crate::Host for Turkish {
            fn comparison_locale(&self) -> Option<&str> {
                Some("tr-TR")
            }
        }
        let source = r#"
Option Compare Text
Sub Main()
    Debug.Print "I" = "ı", "I" = "i", StrComp("İ", "i"), StrComp("I", "ı", vbBinaryCompare)
    Debug.Print "I" Like "[ı]", "HELLO" Like "h[e-f]*"
    Select Case "İ"
    Case "i": Debug.Print "matched"
    End Select
    Debug.Print StrComp("a", "à"), "a" < "À", "à" < "B"
    Debug.Print InStr("aI", "ı"), InStr("aI", "i"), InStrRev("IIi", "ı", compare:=vbUseCompareOption)
    Debug.Print Replace("I/i/İ", "ı", "x"), Join(Split("aIb", "ı", compare:=vbUseCompareOption), "|")
    Debug.Print InStr("éX", "É"), InStr("éX", "X")
End Sub
"#;
        let output = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke_with_host("Main", &[], &mut Turkish)
            .unwrap()
            .immediate_output;
        assert_eq!(
            output,
            [
                "True\tFalse\t0\t-1",
                "True\tTrue",
                "matched",
                "-1\tTrue\tTrue",
                "2\t0\t2",
                "x/i/İ\ta|b",
                "1\t3"
            ]
        );
    }

    #[test]
    fn formats_calendar_dates_and_exact_decimal_amounts() {
        struct Regional(&'static str);
        impl crate::Host for Regional {
            fn comparison_locale(&self) -> Option<&str> {
                Some(self.0)
            }
        }
        let source = r#"
Sub Run()
    Debug.Print FormatDateTime(#2/29/2024 4:05:06 PM#, vbShortDate), FormatDateTime(#2/29/2024 4:05:06 PM#, vbShortTime)
    Debug.Print FormatNumber(CDec("9007199254740993.125"), 3)
    Debug.Print FormatCurrency(-1234.125, 2, UseParensForNegativeNumbers:=vbTrue)
    Debug.Print FormatNumber(0.25, 2, vbFalse, vbFalse, vbFalse)
    Debug.Print FormatPercent(-12.5, 1, UseParensForNegativeNumbers:=vbTrue), FormatPercent(0.0025, 2, vbFalse)
    On Error Resume Next
    Debug.Print FormatDateTime(#2/29/2024#, 7)
    Debug.Print Err.Number
End Sub
"#;
        let module = parse_module(source).unwrap();
        let run = |locale| {
            module
                .load()
                .unwrap()
                .invoke_with_host("Run", &[], &mut Regional(locale))
                .unwrap()
                .immediate_output
        };
        assert_eq!(
            run("en-US"),
            [
                "2/29/2024\t16:05",
                "9,007,199,254,740,993.125",
                "($1,234.13)",
                ".25",
                "(1,250.0%)\t.25%",
                "5"
            ]
        );
        assert_eq!(
            run("ja-JP"),
            [
                "2024/02/29\t16:05",
                "9,007,199,254,740,993.125",
                "(¥1,234.13)",
                ".25",
                "(1,250.0%)\t.25%",
                "5"
            ]
        );
    }

    #[test]
    fn converts_vba_strings_with_case_width_kana_and_ansi_flags() {
        struct JapaneseVba;
        impl Host for JapaneseVba {
            fn comparison_locale(&self) -> Option<&str> {
                Some("ja-JP")
            }
            fn windows_format_conventions(&self) -> bool {
                false
            }
            fn ansi_code_page(&self) -> u16 {
                932
            }
        }
        let module = parse_module(
            r#"
Option Explicit
Const UpperMode = VBA.vbUpperCase
Sub Main()
    Debug.Print StrConv("a", 0)
    Debug.Print StrConv(Conversion:=vbProperCase, String:="aBc-dEF o'NEIL 42HElLo")
    Debug.Print StrConv("abc12", UpperMode + vbWide, 1041)
    Debug.Print StrConv("ガ", vbNarrow, 1041), StrConv("ｶﾞ", vbWide, 1041)
    Debug.Print StrConv("かな", vbKatakana), StrConv("カナ", vbHiragana)
    Debug.Print AscW(Mid$(StrConv("a" & ChrW(55296) & "b", UpperMode), 2, 1))
    Debug.Print IsNull(StrConv(Null, UpperMode))
    Dim data(-1 To 0) As Byte
    data(-1) = 130
    data(0) = 160
    Debug.Print StrConv(data, vbUnicode)
    Debug.Print Format$(#1/19/2024#, "Medium Date")
    On Error Resume Next
    Debug.Print StrConv("a", vbWide, 1033)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print StrConv("a", vbNarrow + vbWide)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        let result = session
            .invoke_with_host("Main", &[], &mut JapaneseVba)
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "a",
                "Abc-def O'neil 42hello",
                "ＡＢＣ１２",
                "ｶﾞ\tガ",
                "カナ\tかな",
                "-10240",
                "True",
                "あ",
                "19-1月-24",
                "5",
                "5",
            ]
        );
    }

    #[test]
    fn binds_declaration_characters_to_the_same_typed_slots() {
        let module = parse_module(
            r#"
Option Explicit
DefDbl A-Z
Private counter&
Private Const Start% = 3
Private Const EndAt As Integer = Start% + 2

Private Sub AssignCount(ByRef count&, Optional ByVal countText$ = "4")
    count = CLng(countText$)
End Sub

Sub Run()
    Dim small%, singleValue!, doubleValue#, money@, name$
    Static saved%
    Dim values%()
    ReDim values%(1 To 2)
    values%(1) = Start
    values(2) = EndAt
    name = "text"
    AssignCount counter&
    saved = saved% + 1
    Debug.Print VarType(small), VarType(singleValue!), VarType(doubleValue), VarType(money@)
    Debug.Print VarType(counter), counter, VarType(name$), name
    Debug.Print VarType(values(1)), values%(1), values(2), saved
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        for saved in ["1", "2"] {
            assert_eq!(
                session.invoke("Run", &[]).unwrap().immediate_output,
                [
                    "2\t4\t5\t6".into(),
                    "3\t4\t8\ttext".into(),
                    format!("2\t3\t5\t{saved}"),
                ]
            );
        }
        for (declaration, use_site, token) in [
            ("Dim small As Integer", "small& = 100", "small&"),
            ("Dim names(3) As String", "Debug.Print names%(1)", "names%"),
            ("Dim amount As Currency", "If False Then Debug.Print amount#", "amount#"),
        ] {
            let source = format!("Sub Run()\nOn Error Resume Next\n{use_site}\n{declaration}\nEnd Sub");
            let error = parse_module(&source).unwrap_err();
            assert!(error.message.contains("Type-declaration character"));
            assert_eq!(&source[error.range.start..error.range.end], token);
        }
        for source in [
            "Dim total% As Integer",
            "Const total% As Integer = 5",
            "Sub Run(ByVal total% As Integer)\nEnd Sub",
        ] {
            assert!(
                parse_module(source)
                    .unwrap_err()
                    .message
                    .contains("cannot accompany As")
            );
        }
    }

    #[test]
    fn dispatches_typed_procedures_and_qualified_class_fields() {
        let class = parse_module(
            r#"
Public Label$
Public Property Get Caption$()
    Caption$ = Label$
End Property
"#,
        )
        .unwrap();
        let module = parse_module(
            r#"
Option Explicit
DefLng A-Z
Function Word$(ByVal index%)
    If index > 1 Then
        Word$ = Word$(index - 1) & "!"
    Else
        Word = "text"
    End If
End Function
Function Index&(ByVal value As Long)
    Index& = value + 1
End Function
Sub Run()
    Dim sample As New Item
    Dim ids&()
    ReDim ids(0 To 1)
    ids&(0) = Index&(6)
    sample.Label$ = Word$(2)
    Debug.Print sample.Caption, sample.Caption$(), sample.Label
    Debug.Print VarType(ids(0)), ids(0), Word(3)
    Support.UnitName$ = sample.Caption
    Debug.Print Support.UnitName, VarType(Support.Price@()), Price
    Debug.Print "x" & (Index&(1)), 2^(3)
End Sub
"#,
        )
        .unwrap();
        let support = parse_module(
            "Public UnitName$\nPublic Function Price@()\nPrice@ = CCur(1.25)\nEnd Function",
        )
        .unwrap()
        .load()
        .unwrap();
        let mut modules = [("Support".into(), support)].into();
        let mut session = module.load_with_classes(&[("Item", class)]).unwrap();
        assert!(session.has_procedure("word$"));
        assert_eq!(
            session
                .invoke_with_project("Run", &[], &mut modules, &mut crate::host::NoHost)
                .unwrap()
                .immediate_output,
            [
                "text!\ttext!\ttext!",
                "3\t7\ttext!!",
                "text!\t6\t1.25",
                "x2\t8"
            ]
        );
        for source in [
            "Function Value$() As String\nEnd Function",
            "Sub Value%()\nEnd Sub",
        ] {
            assert!(parse_module(source).is_err());
        }
    }

    #[test]
    fn binds_named_string_slice_arguments_including_optional_length() {
        let module = parse_module(
            r#"
Sub Run()
    Debug.Print Left(Length:=2, String:="abc"), Right$("abc", Length:=2)
    Debug.Print VBA.Mid$(Start:=2, String:="abcd"), Mid("abcd", 2, Length:=1)
    Debug.Print LenB(LeftB$(Length:=1, String:="AB")), AscW(RightB(String:="AB", Length:=2))
    Debug.Print AscW(MidB$(Length:=2, Start:=3, String:="AB"))
    Debug.Print Len(Mid(String:="abc", Start:=4)), IsNull(Left(String:=Null, Length:=0))
    On Error Resume Next
    Debug.Print Left(String:="abc")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Mid(String:="abc", Position:=2)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Right("abc", String:="xyz")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Mid(String:="abc", Start:=0)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Run", &[])
                .unwrap()
                .immediate_output,
            [
                "ab\tbc", "bcd\tb", "1\t66", "66", "0\tTrue", "449", "448", "450", "5"
            ]
        );
    }

    #[test]
    fn accepts_documented_unary_parameter_names_without_losing_variable_types() {
        let module = parse_module(
            r#"
Sub Run(Optional arg)
    Dim buffer() As Byte, receiver As Object, emptyValue, count As Long
    Debug.Print IsArray(VarName:=buffer), IsMissing(ArgName:=arg), IsObject(Identifier:=receiver)
    Debug.Print IsEmpty(Expression:=emptyValue), IsNull(Expression:=Null)
    Debug.Print VarType(VarName:=count), TypeName(VarName:=count), LenB(Expression:=count)
    Debug.Print Hour(Time:=#12:30 PM#), Month(Date:=#2/29/2024#)
    Debug.Print "[" & Trim$(String:="  VBA  ") & "]"
    On Error Resume Next
    Debug.Print IsObject(Expression:=receiver)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Run", &[])
                .unwrap()
                .immediate_output,
            [
                "True\tTrue\tTrue",
                "True\tTrue",
                "3\tLong\t4",
                "12\t2",
                "[VBA]",
                "448"
            ]
        );
    }

    #[test]
    fn asc_b_and_chr_b_operate_on_raw_string_bytes() {
        let module = parse_module(
            r#"
Sub Run()
    Dim bytes As String
    bytes = ChrB$(CharCode:=255) & ChrB(128)
    Debug.Print LenB(bytes), Len(bytes), AscB(String:=bytes)
    Debug.Print AscB(RightB$(bytes, 1)), AscB(ChrW$(&H3042))
    Debug.Print AscB(ChrB(0)), LenB(ChrB(0)), VarType(AscB(bytes))
    On Error Resume Next
    Debug.Print AscB("")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print AscB(Null)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print ChrB(256)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print ChrB(-1)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Run", &[])
                .unwrap()
                .immediate_output,
            ["2\t1\t255", "128\t66", "0\t1\t2", "5", "94", "5", "5"]
        );
    }

    #[test]
    fn keeps_odd_byte_strings_in_conversions_substrings_and_assignments() {
        struct JapaneseAnsi;
        impl Host for JapaneseAnsi {
            fn ansi_code_page(&self) -> u16 {
                932
            }
        }
        let module = parse_module(
            r#"
Sub Run()
    Dim raw As String, data() As Byte
    raw = StrConv("ABC", vbFromUnicode)
    Debug.Print VarType(raw), Len(raw), LenB(raw), AscW(raw), StrConv(raw, vbUnicode)
    data = raw
    Debug.Print UBound(data), data(0), data(2)
    raw = data
    Debug.Print LenB(raw), StrConv(raw, vbUnicode)
    Debug.Print StrConv(LeftB$(raw, 1), vbUnicode), StrConv(RightB$(raw, 1), vbUnicode)
    Debug.Print LenB(MidB$(raw, 2, 1)), InStrB(1, raw, RightB$(raw, 1))
    MidB$(raw, 3) = StrConv("Z", vbFromUnicode)
    Debug.Print LenB(raw), StrConv(raw, vbUnicode)
    Mid(raw, 1, 1) = ChrW(16961)
    Debug.Print LenB(raw), StrConv(raw, vbUnicode)
    raw = StrConv(ChrW(12354), vbFromUnicode)
    data = raw
    Debug.Print LenB(raw), data(0), data(1)
    Debug.Print StrConv(StrConv(ChrW(8364), vbFromUnicode), vbUnicode)
End Sub
"#,
        )
        .unwrap();
        let result = module
            .load()
            .unwrap()
            .invoke_with_host("Run", &[], &mut JapaneseAnsi)
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "8\t1\t3\t16961\tABC",
                "2\t65\t67",
                "3\tABC",
                "A\tC",
                "1\t3",
                "3\tABZ",
                "3\tABZ",
                "2\t130\t160",
                "?",
            ]
        );
    }

    #[test]
    fn applies_module_deftype_to_declarations_arguments_returns_and_implicit_slots() {
        let module = parse_module(
            r#"
DefInt C-A
DefLng I-J
DefStr X-Z
Public cached
Sub Run()
    Dim counts(1 To 2), a As Double
    ReDim items(1 To 2)
    xName = 42
    Debug.Print VarType(cached), VarType(counts), VarType(a), VarType(items), VarType(xName)
    Debug.Print VarType(another), another, VarType(CountResult(3.5)), CountResult(3.5), XText()
    Debug.Print ReadParamArray(1)
    On Error Resume Next
    another = 32768
    Debug.Print Err.Number
End Sub
Private Function CountResult(ByVal amount)
    CountResult = amount + 3
End Function
Private Function XText()
    XText = 42
End Function
Private Function ReadParamArray(ParamArray amounts())
    ReadParamArray = VarType(amounts)
End Function
"#,
        )
        .unwrap();
        let output = module
            .load()
            .unwrap()
            .invoke("Run", &[])
            .unwrap()
            .immediate_output;
        assert_eq!(
            output,
            ["2\t8194\t5\t8195\t8", "2\t0\t2\t7\t42", "8204", "6",]
        );

        let universal =
            parse_module("DefLng A-Z\nSub Run()\nDim 件数\nDebug.Print VarType(件数)\nEnd Sub")
                .unwrap();
        assert_eq!(
            universal
                .load()
                .unwrap()
                .invoke("Run", &[])
                .unwrap()
                .immediate_output,
            ["3"]
        );
    }

    #[test]
    fn parses_optional_parameter_orders_and_def_type_defaults() {
        let module = parse_module(
            r#"
DefLng A
Sub Run()
    Dim counter As Long
    Report
    Report counter:=counter
    Debug.Print counter
End Sub
Private Sub Report(ByVal Optional amount = 3, ByRef Optional counter As Long, Optional AsInteger%)
    Debug.Print VarType(amount), amount, counter, VarType(AsInteger), AsInteger
    counter = counter + 1
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Run", &[])
                .unwrap()
                .immediate_output,
            ["3\t3\t0\t2\t0", "3\t3\t0\t2\t0", "1"]
        );

        for (source, expected) in [
            (
                "DefLng A\nSub Report(Optional amount)\nEnd Sub",
                "typed by DefType needs a default",
            ),
            (
                "Sub Report(ByVal values() As Long)\nEnd Sub",
                "Array parameters must be passed ByRef",
            ),
            (
                "Sub Report(values(0 To 2) As Long)\nEnd Sub",
                "Array parameters cannot specify bounds",
            ),
            (
                "Sub Report(value As Long, Optional Value As Integer)\nEnd Sub",
                "Duplicate parameter value",
            ),
            (
                "Sub Report(value As Long, ParamArray VALUE())\nEnd Sub",
                "Duplicate parameter value",
            ),
            (
                "Function Total(ByVal total As Long) As Long\nEnd Function",
                "Duplicate parameter total",
            ),
        ] {
            assert!(
                parse_module(source).unwrap_err().message.contains(expected),
                "{source}",
            );
        }
    }

    #[test]
    fn diagnoses_illegal_deftype_directives_before_execution() {
        for (source, expected) in [
            (
                "DefInt A-B\nDefLng B-D",
                "Overlapping DefType letter ranges",
            ),
            ("DefInt A-Z\nDefLng 字", "Overlapping DefType letter ranges"),
            (
                "DefByte Aa",
                "DefType requires a single letter at each range endpoint",
            ),
            (
                "Dim value As Long\nDefInt A",
                "DefType statements must precede declarations",
            ),
            ("DefDec C", "Decimal is only available as a Variant subtype"),
        ] {
            assert_eq!(parse_module(source).unwrap_err().message, expected);
        }
    }

    #[test]
    fn aligns_string_slots_with_lset_and_rset() {
        let class =
            parse_module("Public Text As String * 5\nPublic Values(0 To 1) As String * 4").unwrap();
        let module = parse_module(
            r#"
Sub Run()
    Dim current As String * 4, dynamic As Variant
    LSet current = "a"
    Debug.Print "[" & current & "]"
    RSet current = "b"
    Debug.Print "[" & current & "]"
    RSet current = "abcdef"
    Debug.Print current
    dynamic = "12345"
    LSet dynamic = "x"
    Debug.Print "[" & dynamic & "]"
    Dim c As Box
    Set c = New Box
    With c
        RSet .Text = "a" & ChrW(55296)
        LSet .Values(1) = Left$(current, 2)
        Debug.Print Len(.Text), AscW(Right$(.Text, 1)), "[" & .Values(1) & "]"
    End With
    On Error Resume Next
    LSet current = Null
    Debug.Print Err.Number, current
End Sub
"#,
        )
        .unwrap();
        let result = module
            .load_with_classes(&[("Box", class)])
            .unwrap()
            .invoke("Run", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "[a   ]",
                "[   b]",
                "abcd",
                "[x    ]",
                "5\t-10240\t[ab  ]",
                "94\tabcd",
            ]
        );
    }

    #[test]
    fn formats_custom_scientific_pictures() {
        struct French;
        impl crate::Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let output = parse_module(
            r#"
Sub Main()
    Debug.Print Format$(1234.5, "0.00E+00"), Format$(0.01234, "0.0#e-000")
    Debug.Print Format$(123, "0e-00"), Format$(0, "0.0E+00"), Format$(9.999, "0.00E+00")
    Debug.Print Format$(-0.01234, "0.0E+00%;(0.0E+00%)"), Format$(12, "0.0\E\+")
    Debug.Print Format$(CDec("9007199254740993,125"), "0.000000000000000000E+00")
    Debug.Print Format$(CCur(9.995), "0.00E+00"), Format$(CDec("0,0000000000000000000000000001"), "0.0E+00")
    On Error Resume Next
    Debug.Print Format$(12, "0.0E+")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Main", &[], &mut French)
        .unwrap()
        .immediate_output;
        assert_eq!(
            output,
            [
                "1,23E+03\t1,23e-002",
                "1e02\t0,0E+00\t1,00E+01",
                "(1,2E+00%)\t12,0E+",
                "9,007199254740993125E+15",
                "1,00E+01\t1,0E-28",
                "1,2E+1",
                "0",
            ]
        );
    }

    #[test]
    fn val_reads_numeric_prefixes_and_honors_legacy_suffixes() {
        let result = parse_module(
            r#"
Sub Test()
    Debug.Print Val(String:="    1615 198th Street"), Val("24 and 57"), Val("1,25"), Val("$5")
    Debug.Print VBA.Val("- .5e+2kg"), Val("1e-"), Val("&HFFFF"), Val("&HFFFF&"), Val("&O10")
    Debug.Print Val("50%"), Val("16 &"), Val("2" & vbTab & "9"), Val("n/a")
    On Error Resume Next
    Debug.Print Val("50.5%")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Val("1e900")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Val(Null)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Test", &[])
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "1615198\t24\t1\t0",
                "-50\t1\t-1\t65535\t8",
                "50\t16\t29\t0",
                "13",
                "6",
                "94",
            ]
        );
    }

    #[test]
    fn error_function_uses_the_host_description_and_the_current_error_record() {
        struct Translator;
        impl Host for Translator {
            fn builtin_error_description(&self, number: i32) -> Option<&str> {
                (number == 11).then_some("Division impossible")
            }
        }
        let result = parse_module(
            r#"
Sub Test()
    Dim numeric As Variant
    numeric = 0
    Debug.Print Len(Error), Len(Error(0)), VBA.Error$(ErrorNumber:=11)
    Debug.Print Error(65535), Error(-1), Error$(vbObjectError + 513)
    Debug.Print VBA.Error(11) > numeric
    On Error Resume Next
    Err.Raise 23, "Macro", "Custom description"
    Debug.Print Error(), Error, Err.Number
    Err.Clear
    Error 11
    Debug.Print Error, Err.Number
    Err.Clear
    Debug.Print Error(65536)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Error$(65535.5)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Test", &[], &mut Translator)
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "0\t0\tDivision impossible",
                "Application-defined or object-defined error\tApplication-defined or object-defined error\tApplication-defined or object-defined error",
                "True",
                "Custom description\tCustom description\t23",
                "Division impossible\t11",
                "6",
                "6",
            ]
        );
    }

    #[test]
    fn repeats_vba_characters_without_discarding_utf16_units() {
        struct Western;
        impl Host for Western {
            fn ansi_code_page(&self) -> u16 {
                1252
            }
        }
        let mut session = parse_module(
            r#"
Sub Test()
    Debug.Print String(Character:="ABC", Number:=3), VBA.String$(3, 298), Chr$(128), Asc("€")
    Debug.Print Len(String(3, 0)), AscW(String(2, ChrW(&HD800&))), IsNull(String(Null, "x"))
    On Error Resume Next
    Debug.Print String$(1, Null)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print String(1, "")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print String(-1, "x")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Chr(256)
    Debug.Print Err.Number
End Sub

Sub OverflowCase()
    Debug.Print String(2000000, "x")
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        let result = session.invoke_with_host("Test", &[], &mut Western).unwrap();
        assert_eq!(
            result.immediate_output,
            ["AAA\t***\t€\t128", "3\t-10240\tTrue", "94", "5", "5", "5"]
        );
        assert_eq!(session.invoke("OverflowCase", &[]).unwrap_err().number, 14);
    }

    #[test]
    fn converts_dbcs_characters_and_formats_str_with_a_decimal_point() {
        struct JapaneseEncoding;
        impl Host for JapaneseEncoding {
            fn ansi_code_page(&self) -> u16 {
                932
            }
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let result = parse_module(r#"
Sub Test()
    Debug.Print Asc(String:="あ"), Chr(CharCode:=Asc("あ")), String(2, &HA6)
    Debug.Print Str(Number:="12,5"), Str$(-1.25), Str(CDec("123,25")), Str(CVErr(2007)), IsNull(Str(Null))
End Sub
"#)
        .unwrap().load().unwrap()
        .invoke_with_host("Test", &[], &mut JapaneseEncoding)
        .unwrap();
        assert_eq!(
            result.immediate_output,
            ["-32096\tあ\tｦｦ", " 12.5\t-1.25\t 123.25\tError 2007\tTrue"]
        );
    }

    #[test]
    fn converts_numbers_to_hex_and_oct_strings() {
        let output = parse_module(
            r#"
Sub Main()
    Debug.Print Hex(Number:="255"), VBA.Oct$(459), Hex(Empty), IsNull(Oct(Null))
    Debug.Print Hex(2.5), Hex(3.5), Hex(-1), Hex(-32768), Oct(-1)
    On Error Resume Next
    Debug.Print Hex$(Null)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Oct(2147483648#)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Main", &[])
        .unwrap()
        .immediate_output;
        assert_eq!(
            output,
            [
                "FF\t713\t0\tTrue",
                "2\t4\tFFFF\tFFFF8000\t177777",
                "94",
                "6",
            ]
        );
    }

    #[test]
    fn converts_macintosh_signatures_to_signed_long_values() {
        let output = parse_module(
            r#"
Sub Main()
    Debug.Print VarType(MacID("TEXT")), Hex$(MacID(Constant:="TEXT"))
    Debug.Print Hex$(VBA.MacID("XLS8")), Hex$(MacID("jpg "))
    Debug.Print Hex$(MacID(ChrW(233) & "XYZ")), MacID(ChrW(233) & "XYZ") < 0
    On Error Resume Next
    Debug.Print MacID("ABC")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print MacID("ABCDE")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print MacID(ChrW(28450) & "ABC")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print MacID(Null)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Main", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "3\t54455854",
                "584C5338\t6A706720",
                "8E58595A\tTrue",
                "5",
                "5",
                "5",
                "94"
            ]
        );
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn intrinsic_string_suffixes_keep_their_declared_comparison_types() {
        let source = r#"
Sub Probe()
    Dim variantNumber As Variant, typedNumber As Long
    variantNumber = 10&
    typedNumber = 10
    Debug.Print Hex(16) = variantNumber, Hex$(16) = variantNumber
    Debug.Print VBA.Conversion.Oct(8) = variantNumber, VBA.Conversion.Oct$(8) = variantNumber
    Debug.Print Hex(255) > variantNumber, Oct(8) = typedNumber
    Debug.Print LCase("10") = variantNumber, VBA.Strings.UCase$("10") = variantNumber
    variantNumber = 1&
    Debug.Print Chr(49) = variantNumber, ChrW$(49) = variantNumber
    Debug.Print String(1, "1") = variantNumber, String$(1, "1") = variantNumber
    Debug.Print Space(1) > variantNumber, ChrB(49) > variantNumber
    On Error Resume Next
    Debug.Print Hex$(255) = variantNumber
    Debug.Print Err.Number
End Sub
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Probe", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "False\tTrue",
                "False\tTrue",
                "True\tTrue",
                "False\tTrue",
                "False\tTrue",
                "False\tTrue",
                "True\tTrue",
                "13",
            ]
        );
    }

    #[test]
    fn converts_longlong_without_truncating_radix_strings() {
        let result = parse_module(
            r#"Sub Main()
    Debug.Print Hex(CLngLng("4294967296")), Oct(CLngLng("-2147483649"))
End Sub"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Main", &[])
        .unwrap();
        assert_eq!(
            result.immediate_output,
            ["100000000\t1777777777757777777777"]
        );
    }

    #[test]
    fn encodes_vba_colors_and_validates_components() {
        let output = parse_module(
            r#"
Const DefaultFill As Long = VBA.vbYellow
Sub Main()
    Debug.Print RGB(Blue:=3, Green:=2, Red:=1), RGB(300, 0, 0) = vbRed, DefaultFill
    Debug.Print QBColor(Color:=1), VBA.QBColor(15), VarType(RGB(0, 0, 0)), VBA.vbWhite
    On Error Resume Next
    Debug.Print RGB(-1, 0, 0)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print QBColor(16)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print RGB(Red:=7, Blue:=4)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Main", &[])
        .unwrap()
        .immediate_output;
        assert_eq!(
            output,
            [
                "197121\tTrue\t65535",
                "8388608\t16777215\t3\t16777215",
                "5",
                "5",
                "449"
            ]
        );
    }

    #[test]
    fn timeserial_normalizes_signed_integer_components() {
        let output = parse_module(
            r#"
Sub Main()
    Debug.Print Hour(TimeSerial(6, -15, 0)), Minute(TimeSerial(6, -15, 0))
    Debug.Print VarType(TimeSerial(Second:=0, Hour:=25, Minute:=30)), CDbl(TimeSerial(36, 0, 0))
    Debug.Print CDbl(TimeSerial(0, -360, 0)), Second(TimeSerial(0, 0, 2.5))
    On Error Resume Next
    Debug.Print TimeSerial(32768, 0, 0)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Main", &[])
        .unwrap()
        .immediate_output;
        assert_eq!(output, ["5\t45", "7\t1.5", "-0.25\t2", "6"]);
    }

    #[test]
    fn foreach_locks_array_writes_and_releases_the_lock_on_exit_and_error() {
        let output = parse_module(
            r#"
Sub Main()
    Dim items As Variant, item As Variant
    items = Array(1, 2)
    On Error Resume Next
    For Each item In items
        Debug.Print item
        items(0) = 99
        Debug.Print Err.Number
        Err.Clear
        items = 301
        Debug.Print Err.Number
        Err.Clear
        ReDim items(0 To 4)
        Debug.Print Err.Number
        Exit For
    Next item
    items(0) = 7
    Debug.Print items(0)
    FailLoop items
    Debug.Print Err.Number
    items = 301
    Debug.Print items
End Sub

Private Sub FailLoop(ByRef items As Variant)
    Dim item As Variant
    For Each item In items
        Err.Raise 5
    Next item
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Main", &[])
        .unwrap()
        .immediate_output;
        assert_eq!(output, ["1", "10", "10", "10", "7", "5", "301"]);
    }

    #[test]
    fn reads_byval_array_elements_before_evaluating_later_arguments() {
        let output = parse_module(
            r#"
Private Items() As Long
Sub Main()
    ReDim Items(1 To 2)
    Items(1) = 17
    ShowValues Items(1), ReplaceItems()
    Debug.Print LBound(Items), UBound(Items), Items(1)
End Sub
Private Sub ShowValues(ByVal first As Long, ByVal second As Long)
    Debug.Print first, second
End Sub
Private Function ReplaceItems() As Long
    ReDim Items(1 To 4)
    Items(1) = 32
    ReplaceItems = 40
End Function
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Main", &[])
        .unwrap()
        .immediate_output;
        assert_eq!(output, ["17\t40", "1\t4\t32"]);
    }

    #[test]
    fn runs_the_integrated_language_parity_probe() {
        let result = parse_module(include_str!("../tests/fixtures/language_parity.bas"))
            .unwrap()
            .load()
            .unwrap()
            .invoke("LanguageParity", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "array\t8195\t-1\t0\t20\t23",
                "paramarray\t0\t3",
                "fixed\t[AZ  ]\t4\t1\t2",
                "variant-error\t10\tTrue\t2042",
                "logic\tFalse\tExc\tTrue\t2",
                "time\t7\t1.5",
                "unicode\t-10179",
                "reverse\tcba\t0\t-10240",
                "byte-search\t5\t5",
                "search-lcid\t2\t0",
                "random\t3758214",
                if cfg!(target_os = "macos") {
                    "random-reseed\t5584177\t5584177"
                } else {
                    "random-reseed\t15230513\t15230513"
                },
                "gosub\t2",
                "iif\tsecond",
                "goto\t1",
                "nested-gosub",
                "for-resume\t1",
                "for-resume\t2",
                "negative-date\t-1.75\t18",
                "negative-date-add\t0",
                "negative-date-operators\t-1.5\t-0.5\t5\tFalse\tFalse",
                "fixed-mixed-type\t14",
                "fixed-mixed-value\t5",
                "variant-select\tnumber before text",
                "variant-select-range\ttyped bounds match",
            ]
        );
    }

    #[test]
    fn localizes_builtin_errors_without_changing_raised_descriptions() {
        struct Japanese;
        impl crate::Host for Japanese {
            fn builtin_error_description(&self, number: i32) -> Option<&str> {
                (number == 6).then_some("オーバーフローしました。")
            }
        }
        let code = r#"
Sub Main()
    On Error Resume Next
    Debug.Print CSng(1E40)
    Debug.Print Err.Number, Err.Description
    Err.Clear
    Debug.Print CLng(2.5)
    Error 6
    Debug.Print Err.Description
    Err.Clear
    Err.Raise 6
    Debug.Print Err.Description
    Err.Clear
    Err.Raise 6, "Probe", "custom"
    Debug.Print Err.Description
    Err.Clear
    Debug.Print DateAdd(ChrW(&HD800&), 1, #1/1/2024#)
    Debug.Print Err.Number
    Err.Clear
    Err.Raise 6, "Probe", ChrW(&HD800&)
    Debug.Print Err.Number
End Sub
"#;
        let output = parse_module(code)
            .unwrap()
            .load()
            .unwrap()
            .invoke_with_host("Main", &[], &mut Japanese)
            .unwrap()
            .immediate_output;
        assert_eq!(
            output,
            [
                "6\tオーバーフローしました。",
                "2",
                "オーバーフローしました。",
                "オーバーフローしました。",
                "custom",
                "5",
                "5",
            ]
        );
    }

    #[test]
    fn vba_trim_preserves_original_string_data_and_uses_regional_coercion() {
        struct French;
        impl Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let result = parse_module(
            r#"
Sub Run()
    Dim raw As String, surrogate As String
    raw = " " & ChrB(65)
    surrogate = " " & ChrW(&HD800&) & " "
    Debug.Print LenB(LTrim$(raw)), AscB(LTrim$(raw)), LenB(RTrim$(raw))
    Debug.Print LenB(Trim$(raw)), AscB(Trim$(raw)), AscW(Trim$(surrogate))
    Debug.Print Len(LTrim$(surrogate)), Len(RTrim$(surrogate)), Len(Trim$("   "))
    Debug.Print Len(Trim$(vbTab & " " & ChrW(160))), Trim$(12.5), IsNull(Trim(Null))
    On Error Resume Next
    Debug.Print Trim$(Null)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut French)
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "1\t65\t3",
                "1\t65\t-10240",
                "2\t2\t0",
                "3\t12,5\tTrue",
                "94"
            ]
        );
    }

    #[test]
    fn distinguishes_bare_octal_literals_from_infix_concatenation() {
        let output = parse_module(
            r#"
#If &17 = 15 Then
Const Enabled = True
#Else
Const Enabled = False
#End If
Sub Run()
    Debug.Print Enabled, &17, &17& + 1, -&10, "field"&17
    Debug.Print &17 & &10, (3&17), "name" & 17
    On 1 GoSub &20
    GoTo &21
&20: Debug.Print "octal target"
    Return
&21 End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "True\t15\t16\t-8\tfield17",
                "158\t317\tname17",
                "octal target"
            ]
        );
        for source in [
            "Sub Run()\nDebug.Print &18\nEnd Sub",
            "Sub Run()\nDebug.Print & 17\nEnd Sub",
            "Sub Run()\n16: Debug.Print 0\n&20 End Sub",
        ] {
            assert!(parse_module(source).is_err(), "{source}");
        }
    }

    #[test]
    fn resolves_integer_line_labels_by_value_across_radixes_and_suffixes() {
        let output = parse_module(
            r#"
Sub Run()
    On Error GoTo &O144
    On 2 GoSub &O12, 11%
    GoTo &HFFFF&
10: Debug.Print "unused"
    Return
&H000B: Debug.Print "selected"
    Return
&HFFFF& Error 11
    Exit Sub
100: Debug.Print Erl, Err.Number
    Resume Next
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(output.immediate_output, ["selected", "65535\t11"]);
        for source in [
            "Sub Run()\n10: Debug.Print 1\n&O12 End Sub",
            "Sub Run()\n&HFFFF End Sub",
            "Sub Run()\n12.0& End Sub",
            "Sub Run()\n&H80000000& End Sub",
        ] {
            assert!(parse_module(source).is_err(), "{source}");
        }
    }

    #[test]
    fn branches_to_long_line_labels_and_reports_them_in_erl() {
        let module = parse_module(
            r#"
Sub Main()
    On Error GoTo Handler
    On 1 GoSub 68000
    GoSub 2147483647
    Debug.Print "not reached"
68000: Debug.Print "subroutine"
70000 Error 11
    Return
Handler:
    Debug.Print Erl, Err.Number
    Resume Next
2147483647 End Sub
"#,
        )
        .unwrap();
        let output = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(output.immediate_output, ["subroutine", "70000\t11"]);

        for source in [
            "Sub Run()\n2147483648 End Sub",
            "Sub Run()\nOn 1 GoTo 2147483648\nEnd Sub",
            "Sub Run()\n70000: Debug.Print 1\n070000 End Sub",
        ] {
            assert!(parse_module(source).is_err(), "{source}");
        }
    }

    #[test]
    fn erl_reports_numbered_source_lines_through_errors_and_resume() {
        let result = parse_module(include_str!("../tests/fixtures/error_line_parity.bas"))
            .unwrap()
            .load()
            .unwrap()
            .invoke("ErrorLineParity", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "initial\t0",
                "local\t10\t7",
                "clear\t10",
                "callee\t20\t13",
                "handler\t200\t6",
                "resumed\t0\t0",
            ]
        );
    }

    #[test]
    fn erl_uses_the_call_site_without_replacing_the_original_diagnostic() {
        let source = r#"
Sub CatchLocally()
    On Error Resume Next
40000: Err.Raise 13
    Err.Clear
    Debug.Print Erl, Err.Number, Err.Description
    On Error GoTo 0
    Debug.Print Erl
End Sub
Sub CatchNestedCall()
    On Error GoTo Handler
50: Intermediate
    Exit Sub
Handler:
    Debug.Print Erl, Err.Number, Err.Source, Err.Description
End Sub
Sub CatchUnnumberedCall()
    On Error Resume Next
    Intermediate
    Debug.Print Erl, Err.Number
End Sub
Sub Unhandled()
80: Intermediate
End Sub
Private Sub Intermediate()
200: DeepFailure
End Sub
Private Sub DeepFailure()
300: Err.Raise 13, "DeepFailure", "original source"
End Sub
"#;
        let mut session = parse_module(source).unwrap().load().unwrap();
        assert_eq!(
            session
                .invoke("CatchLocally", &[])
                .unwrap()
                .immediate_output,
            ["40000\t0\t", "0"]
        );
        assert_eq!(
            session
                .invoke("CatchNestedCall", &[])
                .unwrap()
                .immediate_output,
            ["50\t13\tDeepFailure\toriginal source"]
        );
        assert_eq!(
            session
                .invoke("CatchUnnumberedCall", &[])
                .unwrap()
                .immediate_output,
            ["0\t13"]
        );

        let error = session.invoke("Unhandled", &[]).unwrap_err();
        assert_eq!(error.number, 13);
        let origin = error.range.unwrap();
        assert!(
            source[origin.start..]
                .starts_with("Err.Raise 13, \"DeepFailure\", \"original source\"")
        );
    }

    #[test]
    fn constants_keep_the_declared_type_of_local_and_project_expressions() {
        let project = super::ProjectConstants::from_modules(
            &[super::ConstantModule {
                name: "Limits",
                source: "Public Const Maximum = 32767, Flexible As Variant = 32767, Tagged& = 5\n",
                exports_constants: true,
                compiler_constants: &[],
            }],
            &[],
        );
        let source = r#"
Private Const AliasFixed = Limits.Maximum
Private Const AliasFlexible = Limits.Flexible
Private Const AliasTagged = Limits.Tagged
Private Const CompilePromotion = AliasFlexible + 1
Private Const TextValue As Variant = "7", NumericValue As Variant = 7
Private Const BothVariantsCompare = TextValue = NumericValue
Private Const TypedTextCompares = "7" = NumericValue

Sub Main()
    Const LocalFixed = AliasFixed, LocalFlexible = AliasFlexible
    Debug.Print CompilePromotion, BothVariantsCompare, TypedTextCompares
    Debug.Print TypeName(LocalFixed), TypeName(LocalFlexible + 1), TypeName(AliasTagged)
    On Error Resume Next
    Debug.Print LocalFixed + 1
    Debug.Print Err.Number
End Sub
"#;
        let result = super::parse_module_with_bindings(source, &[], &[], &project)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            ["32768\tFalse\tTrue", "Integer\tLong\tLong", "6"]
        );
        assert!(
            super::parse_module_with_bindings(
                "Private Const OutOfRange = Limits.Maximum + 1\n",
                &[],
                &[],
                &project,
            )
            .is_err()
        );
    }

    #[test]
    fn ambiguous_project_constants_do_not_fall_back_to_host_or_vba_constants() {
        let input = |name, source| super::ConstantModule {
            name,
            source,
            exports_constants: true,
            compiler_constants: &[],
        };
        let modules = [
            input("First", "Public Const HostSize = 7, vbCrLf = 1\n"),
            input("Second", "Public Const HostSize = 8, vbCrLf = 2\n"),
            input("Broken", "Public Const HostOnly = UnknownConstant\n"),
        ];
        let project = super::ProjectConstants::default()
            .with_library_lookup(|name| match name {
                "hostsize" | "hostonly" | "otherhost" => Some(Value::Long(99)),
                _ => None,
            })
            .resolve_modules(&modules, &[]);
        let compile = |source: &str| super::parse_module_with_bindings(source, &[], &[], &project);
        for (name, message) in [
            ("HostSize", "Ambiguous VBA project constant"),
            ("vbCrLf", "Ambiguous VBA project constant"),
            ("HostOnly", "Unresolved VBA project constant"),
        ] {
            let error = compile(&format!("Private Const Limit = {name}\n"))
                .err()
                .unwrap();
            assert_eq!(error.message, message);
        }
        let module = compile(
            r#"
Private Const HostSize = 10
Private Const All = HostSize + Second.HostSize + First.vbCrLf + OtherHost
Sub Main()
    Debug.Print All, Len(VBA.vbCrLf)
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["118\t2"]
        );
    }

    #[test]
    fn conditional_constants_promote_variant_numeric_results() {
        let result = parse_module(
            r#"
Option Compare Binary
#Const Limit = 32767
#Const Wider = Limit + 1
#Const Biggest = CLng(2147483647)
#If Wider = 32768 And Biggest + 1 = 2147483648# And "a" = "A" Then
Sub Main()
    Debug.Print "runtime" = "RUNTIME"
End Sub
#Else
Sub Main()
    Debug.Print "wrong branch"
End Sub
#End If
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Main", &[])
        .unwrap();
        assert_eq!(result.immediate_output, ["False"]);
    }

    #[test]
    fn reports_distinct_errors_for_invalid_vba_argument_mappings() {
        let output = parse_module(
            r#"
Sub Main()
    On Error Resume Next
    RequireValue , 11
    Debug.Print Err.Number
    Err.Clear
    RequireValue Later:=13
    Debug.Print Err.Number
    Err.Clear
    RequireValue 1, First:=2
    Debug.Print Err.Number
    Err.Clear
    RequireValue First:=1, First:=2, Later:=3
    Debug.Print Err.Number
    Err.Clear
    RequireValue First:=1, Unknown:=3
    Debug.Print Err.Number
    Err.Clear
    RequireValue 1, 2, 3
    Debug.Print Err.Number
    PrintOptional 1, , 5
End Sub
Private Sub RequireValue(ByVal First As Long, Optional ByVal Later As Long = 7)
    Debug.Print First, Later
End Sub
Private Sub PrintOptional(ByVal First As Long, Optional ByVal Middle As Long = 3, Optional ByVal Last As Long = 4)
    Debug.Print First, Middle, Last
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Main", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            ["448", "449", "448", "448", "448", "450", "1\t3\t5"]
        );
    }

    #[test]
    fn reads_vba_scalar_arguments_after_later_expressions_as_in_mac_excel() {
        let output = parse_module(
            r#"
Private current As Long
Public Sub Run()
    current = 7
    Capture current, ChangeCurrent()
    current = 8
    Capture Copy:=current, Later:=ChangeCurrent()
    current = 9
    Capture Later:=ChangeCurrent(), Copy:=current
    current = 10
    CaptureRef Target:=current, Later:=ChangeCurrent()
    Debug.Print current
End Sub
Private Sub Capture(ByVal Copy As Long, ByVal Later As Long)
    Debug.Print Copy, Later, current
End Sub
Private Sub CaptureRef(ByRef Target As Long, ByVal Later As Long)
    Capture Target, Later
    Target = Target + 1
End Sub
Private Function ChangeCurrent() As Long
    current = 42
    ChangeCurrent = 99
End Function
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            ["42\t99\t42", "42\t99\t42", "42\t99\t42", "42\t99\t42", "43"]
        );
    }

    #[test]
    fn binds_byref_against_current_array_and_releases_on_failed_binding() {
        let output = parse_module(
            r#"
Private Items() As Long
Sub Main()
    ReDim Items(1 To 2)
    Items(1) = 17
    Capture Items(1), ReplaceItems()
    Debug.Print Items(1), UBound(Items)
    On Error Resume Next
    Capture Items(4), ShrinkItems()
    Debug.Print Err.Number, Items(1)
    ReDim Preserve Items(1 To 3)
    Debug.Print UBound(Items)
End Sub
Private Sub Capture(ByRef first As Long, ByVal second As Long)
    Debug.Print first, second
    first = first + 1
End Sub
Private Function ReplaceItems() As Long
    ReDim Items(1 To 4)
    Items(1) = 32
    ReplaceItems = 40
End Function
Private Function ShrinkItems() As Long
    ReDim Preserve Items(1 To 1)
    ShrinkItems = 0
End Function
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Main", &[])
        .unwrap()
        .immediate_output;
        assert_eq!(output, ["32\t40", "33\t4", "9\t33", "3"]);
    }

    #[test]
    fn locks_array_bounds_while_a_procedure_holds_an_element_byref() {
        let output = parse_module(include_str!("../tests/fixtures/byref_array_element.bas"))
            .unwrap()
            .load()
            .unwrap()
            .invoke("ArrayElementRefs", &[])
            .unwrap()
            .immediate_output;
        assert_eq!(
            output,
            ["42\t42", "10", "10", "43\t1", "5\t99", "7\t99", "99"]
        );
    }

    #[test]
    fn host_inout_array_arguments_preserve_aliases_and_stage_copy_back() {
        struct Host;
        impl crate::Host for Host {
            fn global(
                &mut self,
                name: &str,
                _: &[Value],
            ) -> Result<Option<Value>, crate::HostError> {
                assert_eq!(name, "probe");
                Ok(Some(Value::Object(crate::ObjectHandle(1))))
            }

            fn array_reference_parameters(
                &self,
                _: crate::ObjectHandle,
                member: &str,
                count: usize,
            ) -> Result<Vec<(usize, i16)>, crate::HostError> {
                if member == "namedoutput" {
                    assert_eq!(count, 4);
                    Ok(vec![(1, 3), (2, 3)])
                } else {
                    Ok(vec![(0, 3), (1, 3)])
                }
            }

            fn member_parameter_names(
                &self,
                _: crate::ObjectHandle,
                name: &str,
            ) -> Result<Option<Vec<String>>, crate::HostError> {
                Ok((name == "namedoutput").then(|| {
                    ["Input", "First", "Second", "OptionalFlag"]
                        .map(str::to_owned)
                        .to_vec()
                }))
            }

            fn member_with_array_references(
                &mut self,
                _: crate::ObjectHandle,
                name: &str,
                arguments: &[Value],
                references: &[Option<usize>],
                arrays: &[&Value],
            ) -> Result<(Value, Vec<Value>), crate::HostError> {
                let alias = matches!(name, "update" | "populate");
                if name == "namedoutput" {
                    assert_eq!(references, [None, Some(1), Some(0), None]);
                    assert_eq!(
                        arguments,
                        [
                            Value::Integer(5),
                            Value::Empty,
                            Value::Empty,
                            Value::Missing
                        ]
                    );
                } else {
                    assert_eq!(references, [Some(0), Some(usize::from(!alias))]);
                }
                let replacements = arrays
                    .iter()
                    .enumerate()
                    .map(|(index, array)| {
                        let Value::Array(array) = array else { panic!() };
                        let bounds = if name == "populate" {
                            assert!(array.bounds().is_empty());
                            vec![(-1, -1)]
                        } else if name == "resize" && index == 1 {
                            vec![(9, 9)]
                        } else {
                            array.bounds().to_vec()
                        };
                        let values = crate::array_indices(&bounds)
                            .map(|_| {
                                Value::Long(if name == "namedoutput" {
                                    (index as i32 + 1) * 11
                                } else {
                                    42
                                })
                            })
                            .collect();
                        Value::Array(Box::new(
                            crate::VbaArray::from_typed_automation_values(3, bounds, values)
                                .unwrap(),
                        ))
                    })
                    .collect();
                Ok((Value::Empty, replacements))
            }
        }
        let output = parse_module(
            r#"
Sub Main()
    Dim first(-2 To -1, 5 To 6) As Long, second(10 To 10) As Long
    first(-1, 6) = 3
    Probe.Update first, first
    Debug.Print first(-1, 6)
    first(-1, 6) = 7
    On Error Resume Next
    Probe.Resize first, second
    Debug.Print Err.Number, first(-1, 6), second(10)
    Dim outgoing() As Long
    Probe.Populate outgoing, outgoing
    Debug.Print LBound(outgoing), outgoing(-1)
    On Error GoTo 0
    Probe.NamedOutput Second:=second, Input:=5, First:=first
    Debug.Print first(-1, 6), second(10)
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Main", &[], &mut Host)
        .unwrap()
        .immediate_output;
        assert_eq!(output, ["42", "10\t7\t0", "-1\t42", "22\t11"]);
    }

    #[test]
    fn parses_german_short_dates_and_japanese_clock_strings() {
        struct Locale(&'static str);
        impl crate::Host for Locale {
            fn comparison_locale(&self) -> Option<&str> {
                Some(self.0)
            }
        }
        let module = parse_module(
            r#"
Sub German()
    Debug.Print IsDate("29.02.2024"), CDate("29.02.2024 18:05") = #2/29/2024 6:05 PM#
    Debug.Print CDate("03.02.2024") = #2/3/2024#, IsDate("30.02.2024")
    Debug.Print CDate(CStr(#2/29/2024#)) = #2/29/2024#
End Sub
Sub Japanese()
    Debug.Print IsDate("2024年2月29日午後5時20分06秒")
    Debug.Print CDate("2024年2月29日午後5時20分06秒") = #2/29/2024 5:20:06 PM#
    Debug.Print Hour(TimeValue("午前12時")), Hour(TimeValue("午後12時")), Hour(TimeValue("5時"))
End Sub
"#,
        )
        .unwrap();
        let run = |name, locale| {
            module
                .load()
                .unwrap()
                .invoke_with_host(name, &[], &mut Locale(locale))
                .unwrap()
                .immediate_output
        };
        assert_eq!(
            run("German", "de-DE"),
            ["True\tTrue", "True\tFalse", "True"]
        );
        assert_eq!(run("Japanese", "ja-JP"), ["True", "True", "0\t12\t5"]);
    }

    #[test]
    fn translates_calendar_names_and_uses_the_configured_start_of_week() {
        struct Locale(&'static str);
        impl crate::Host for Locale {
            fn comparison_locale(&self) -> Option<&str> {
                Some(self.0)
            }
        }
        let module = parse_module(
            r#"
Sub Main()
    Debug.Print WeekdayName(1), WeekdayName(7, True, vbMonday)
    Debug.Print MonthName(Month:=3), MonthName(10, Abbreviate:=True)
    On Error Resume Next
    Debug.Print MonthName(13)
    Debug.Print Err.Number
    Debug.Print WeekdayName(0)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let run = |locale| {
            module
                .load()
                .unwrap()
                .invoke_with_host("Main", &[], &mut Locale(locale))
                .unwrap()
                .immediate_output
        };
        assert_eq!(run("en-US"), ["Sunday\tSun", "March\tOct", "5", "5"]);
        assert_eq!(run("en-GB"), ["Monday\tSun", "March\tOct", "5", "5"]);
        assert_eq!(run("de-DE"), ["Montag\tSo", "März\tOkt", "5", "5"]);
        assert_eq!(run("ja-JP"), ["日曜日\t日", "3月\t10月", "5", "5"]);
    }

    #[test]
    fn weekday_and_date_to_string_respect_regional_settings() {
        struct Regional;
        impl crate::Host for Regional {
            fn comparison_locale(&self) -> Option<&str> {
                Some("en-GB")
            }
        }
        let output = parse_module(r#"
Sub Main()
    Dim assigned As String
    assigned = #2/29/2024#
    Debug.Print assigned, CStr(#2/29/2024 4:05:06 PM#), CStr(#4:05:06 PM#)
    Debug.Print Weekday("02/06/2024"), Weekday("02/06/2024", vbUseSystem)
    Debug.Print VarType(Weekday(#6/2/2024#)), IsNull(Weekday(Null)), Weekday(FirstDayOfWeek:=vbSaturday, Date:=#6/2/2024#)
    On Error Resume Next
    Debug.Print Weekday(#6/2/2024#, 8)
    Debug.Print Err.Number
End Sub
"#)
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Main", &[], &mut Regional)
        .unwrap()
        .immediate_output;
        assert_eq!(
            output,
            [
                "29/02/2024\t29/02/2024 16:05:06\t16:05:06",
                "1\t7",
                "2\tTrue\t2",
                "5",
            ],
        );
    }

    #[test]
    fn datepart_and_datediff_use_calendar_boundaries_and_week_rules() {
        let module = parse_module(r#"
Sub Main()
    Debug.Print DateDiff("yyyy", #12/31/2023#, #1/1/2024#), DateDiff("d", #3/1/2024#, #2/28/2024#)
    Debug.Print DateDiff("ww", #6/1/2024#, #6/2/2024#), DateDiff("ww", #6/1/2024#, #6/2/2024#, vbMonday)
    Debug.Print DateDiff("w", #6/1/2024#, #6/9/2024#), DateDiff("s", #12/29/1899 11:59:59 PM#, #12/30/1899#)
    Debug.Print DatePart("q", #5/1/2024#), DatePart("y", #3/1/2024#), DatePart("w", #6/2/2024#, vbMonday)
    Debug.Print DatePart("ww", #1/1/2021#, vbMonday, vbFirstFourDays), DatePart("ww", #1/4/2021#, vbMonday, vbFirstFourDays)
    Debug.Print VarType(DatePart("d", #1/1/2024#)), VarType(DateDiff("d", #1/1/2024#, #1/2/2024#))
    On Error Resume Next
    Debug.Print DateDiff("s", #1/1/1900#, #1/1/2000#)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print DatePart("invalid", #1/1/2024#)
    Debug.Print Err.Number
End Sub
"#).unwrap();
        let output = module
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap()
            .immediate_output;
        assert_eq!(
            output,
            [
                "1\t-2", "1\t0", "1\t1", "2\t61\t7", "53\t1", "2\t3", "6", "5"
            ]
        );
    }

    #[test]
    fn converts_dates_and_fixed_point_numbers_using_regional_input_rules() {
        struct Regional(&'static str);
        impl crate::Host for Regional {
            fn comparison_locale(&self) -> Option<&str> {
                Some(self.0)
            }
        }
        let run = |locale, source| {
            parse_module(source)
                .unwrap()
                .load()
                .unwrap()
                .invoke_with_host("Run", &[], &mut Regional(locale))
                .unwrap()
                .immediate_output
        };
        let dates = r#"
Sub Run()
    Dim d As Date
    d = "05/06/07"
    Debug.Print Year(d), Month(d), Day(d)
    Debug.Print Month(#5/6/2007#), Day(#5/6/2007#)
End Sub
"#;
        assert_eq!(run("en-US", dates), ["2007\t5\t6", "5\t6"]);
        assert_eq!(run("en-GB", dates), ["2007\t6\t5", "5\t6"]);
        assert_eq!(run("ja-JP", dates), ["2005\t6\t7", "5\t6"]);
        assert_eq!(
            run(
                "ja-JP",
                r#"
Sub Run()
    Debug.Print Day(CDate("2024年2月29日")), CCur("¥1,234.5678")
    On Error Resume Next
    Debug.Print CDec("1,23")
    Debug.Print Err.Number
End Sub
"#
            ),
            ["29\t1234.5678", "13"]
        );
        assert_eq!(
            run(
                "de-DE",
                r#"
Sub Run()
    Debug.Print CCur("(€1.234,56785)"), CDec("9.007.199.254.740.993,0001")
    Debug.Print CDbl("1.234,5"), "1.234,5" + CCur(1), IsNumeric("1.234,5")
End Sub
"#
            ),
            ["-1234.5678\t9007199254740993.0001", "1234.5\t1235.5\tTrue"]
        );
        assert_eq!(
            run(
                "fr-FR",
                r#"
Sub Run()
    Debug.Print CCur("1 234,56785 €"), CDec("9 007 199 254 740 993,0001")
    Debug.Print CDec("1 234e-2"), CDbl("5,25e2")
    Debug.Print Year(CDate("29 févr. 2024")), Month(CDate("01/02/2024")), Hour(CDate("29 février 2024 18:15"))
    Debug.Print MonthName(2), WeekdayName(Weekday(#2/29/2024#, vbMonday), False, vbMonday), FormatCurrency(1234.5, 2)
    Debug.Print CCur("1 234,5678 €") + CDec("0,00001")
    Debug.Print IsNumeric("12 34,56"), IsNumeric("1,2 3"), IsNumeric("1e1 234")
    Debug.Print CStr(CCur(-1234.5)), CStr(CDec("9007199254740993,0001"))
End Sub
"#
            ),
            [
                "1234.5678\t9007199254740993.0001",
                "12.34\t525",
                "2024\t2\t18",
                "février\tjeudi\t1\u{202f}234,50\u{a0}€",
                "1234.56781",
                "False\tFalse\tFalse",
                "-1234,5\t9007199254740993,0001",
            ]
        );
        assert_eq!(
            run(
                "pt-BR",
                r#"
Sub Run()
    Debug.Print CCur("(R$ 1.234,56785)"), CDec("9.007.199.254.740.993,0001")
    Debug.Print CDbl("1.234,5"), IsNumeric("12.34,56")
    Debug.Print FormatCurrency(1234.5, 2)
    Debug.Print Month(CDate("01/02/2024")), Day(CDate("29 de fevereiro de 2024"))
    Debug.Print Month(CDate("10 mar. 2024")), MonthName(3), WeekdayName(1, False, vbSunday)
    Debug.Print FormatDateTime(#2/29/2024#, vbLongDate)
    On Error Resume Next
    Debug.Print CCur("R 12,50")
    Debug.Print Err.Number
End Sub
"#
            ),
            [
                "-1234.5678\t9007199254740993.0001",
                "1234.5\tFalse",
                "R$\u{a0}1.234,50",
                "2\t29",
                "3\tmarço\tdomingo",
                "quinta-feira, 29 de fevereiro de 2024",
                "13",
            ]
        );
    }

    #[test]
    fn converts_hijri_dates_and_retains_the_project_calendar_between_calls() {
        let source = include_str!("../tests/fixtures/hijri_parity.bas");
        let mut session = parse_module(source).unwrap().load().unwrap();
        assert_eq!(
            session.invoke("HijriParity", &[]).unwrap().immediate_output,
            [
                "hijri\t1445\t1\t1",
                "numeric-parse\tTrue",
                "custom\t1445-01-01",
                "month-end\t3\t1\t2",
                "gregorian\t2023\t7\t18\t45125",
            ]
        );
        let source = r#"
Sub UseHijri()
    Calendar = vbCalHijri
End Sub
Sub ReadCalendar()
    Debug.Print Calendar, Year(CDate("1 Muharram 1445"))
    On Error Resume Next
    Calendar = 2
    Debug.Print Err.Number, Calendar
End Sub
"#;
        let mut session = parse_module(source).unwrap().load().unwrap();
        session.invoke("UseHijri", &[]).unwrap();
        assert_eq!(
            session
                .invoke("ReadCalendar", &[])
                .unwrap()
                .immediate_output,
            ["1\t1445", "5\t1"]
        );
    }

    #[test]
    fn parses_hijri_month_names_with_multiple_words_and_local_digits() {
        struct Arabic;
        impl crate::Host for Arabic {
            fn comparison_locale(&self) -> Option<&str> {
                Some("ar-SA")
            }
        }
        let module = parse_module(
            r#"
Sub Check()
    Calendar = vbCalHijri
    Debug.Print Month(CDate("1 Rabi I 1445")), Month(CDate("1 Dhu al-Hijjah 1445"))
    Debug.Print Month(CDate("١ ربيع الأول ١٤٤٥")), Year(CDate("۱ جمادى الآخرة ۱۴۴۵"))
    Debug.Print Hour(CDate("١ رمضان ١٤٤٥ ١٨:٣٠")), Minute(CDate("۱ رمضان ۱۴۴۵ ۱۸:۳۰"))
    Debug.Print Format$(DateSerial(1445, 3, 1), "mmmm")
    Debug.Print IsDate("1 Dhu al-Qadah 1445 99"), IsDate("1 Jumada 1445")
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        let result = session.invoke_with_host("Check", &[], &mut Arabic).unwrap();
        assert_eq!(
            result.immediate_output,
            ["3\t12", "3\t1445", "18\t30", "ربيع الأول", "False\tFalse"]
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn converts_saudi_currency_and_local_digits_without_losing_precision() {
        struct SaudiArabic;
        impl crate::Host for SaudiArabic {
            fn comparison_locale(&self) -> Option<&str> {
                Some("ar-SA")
            }
        }
        let module = parse_module(
            r#"
Sub Check()
    Debug.Print CDec("٩٬٠٠٧٬١٩٩٬٢٥٤٬٧٤٠٬٩٩٣٫٠٠٠١")
    Debug.Print CCur("(۱٬۲۳۴٫۵۶۷۸۵ ر.س.‏)"), CDbl("٥٫٢٥D+٢")
    Debug.Print Month(CDate("٢١/١١/٢٠٢٤")), Hour(CDate("۱۸:۳۰"))
    Debug.Print IsNumeric("١٢٬٣٤٫٥"), IsNumeric("١٢٣٫٤٬٥"), IsNumeric("١٢٣.٥")
    On Error Resume Next
    Debug.Print CCur("٩٢٢٬٣٣٧٬٢٠٣٬٦٨٥٬٤٧٧٫٥٨٠٨")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module
            .load()
            .unwrap()
            .invoke_with_host("Check", &[], &mut SaudiArabic)
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "9007199254740993.0001",
                "-1234.5678\t525",
                "11\t18",
                "False\tFalse\tFalse",
                "6"
            ]
        );
    }

    #[test]
    fn formats_custom_numeric_pictures_with_internal_literal_separators() {
        struct English;
        impl crate::Host for English {
            fn comparison_locale(&self) -> Option<&str> {
                Some("en-US")
            }
        }
        let module = parse_module(
            r#"
Sub Check()
    Debug.Print Format$(42, "000-00-0000"), Format$(12345678, "00-000")
    Debug.Print Format$(12, "0"" kg ""0"), Format$(12.345, "00.0\:00")
    Debug.Print Format$(-12345, "00-000;(00-000)"), Format$(0.125, "0%0.0")
    Debug.Print Format$(CCur(1.25), "0.0""-""0")
End Sub
"#,
        )
        .unwrap();
        let output = module
            .load()
            .unwrap()
            .invoke_with_host("Check", &[], &mut English)
            .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "000-00-0042\t12345-678",
                "1 kg 2\t12.3:45",
                "(12-345)\t1%2.5",
                "1.2-5"
            ]
        );
    }

    #[test]
    fn formats_japanese_medium_time_and_numeric_pictures_like_excel() {
        struct Japanese;
        impl Host for Japanese {
            fn comparison_locale(&self) -> Option<&str> {
                Some("ja-JP")
            }
        }
        let source = r#"
Sub Main()
    Debug.Print Format$(#4:05:06 PM#, "Medium Time")
    Debug.Print Format$(#12:05:06 AM#, "Medium Time")
    Debug.Print Format$(#4:05:06 PM#, "hh:nn AM/PM")
    Debug.Print Format$(2.675, "0.00")
    Debug.Print Format$(-0.001, "0.00;(0.00);""zero""")
    Debug.Print Format$(0.001, "0.00;(0.00);""zero""")
    Debug.Print Format$(0.001, "0.00%%")
    Debug.Print Format$(0.123, "0.0%%")
    Debug.Print Format$(0.123, "0.0%\%")
End Sub
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke_with_host("Main", &[], &mut Japanese)
            .unwrap();
        assert_eq!(
            result.immediate_output,
            ["04:05 午後", "12:05 午前", "04:05 PM", "2.68", "zero", "zero", "10.00%%", "1230.0%%", "12.3%%"],
        );
    }

    #[test]
    fn formats_named_vba_pictures_and_validates_arguments() {
        struct AmericanEnglish;
        impl crate::Host for AmericanEnglish {
            fn comparison_locale(&self) -> Option<&str> {
                Some("en-US")
            }
        }
        let module = parse_module(
            r####"
Sub Run()
    Debug.Print VBA.Format(23), Format$(1234.567, "Fixed"), Format(1234.567, "Standard")
    Debug.Print Format(0.5125, "Percent"), Format(1234.567, "Scientific"), Format(1234.567, "Currency")
    Debug.Print Format(0, "On/Off"), Format(-1, "Yes/No"), Format(1.5, "True/False")
    Debug.Print Format(Format:="Short Date", Expression:=#2/29/2024#)
    Debug.Print Format$(#2/29/2024 4:05:06 PM#, "Medium Time")
    Debug.Print Format$(#2/29/2024 4:05:06 PM#, "yyyy-mm-dd""T""hh:mm:ss am/pm")
    Debug.Print Format$(#2/29/2024#, "dddd, mmm d yyyy")
    Debug.Print Format$(#2/29/2024#, "w ww q y", vbMonday, vbFirstFourDays)
    Debug.Print Format$("HELLO", "<"), Format$("mixed Case", ">")
    Debug.Print Format$(5459.4, "##,##0.00"), Format$(5, "0.00%"), Format$(1.25, "000.000#")
    Debug.Print Format$(0.125, ".###"), Format$(1230000, "0,,.00")
    Debug.Print Format$(-1234.5, "$#,##0.00;($#,##0.00)"), Format$(0, "0;(0);""Zero""")
    Debug.Print Format(Null, "0;;""Zero"";""Missing""")
    Debug.Print "[" & Format$("ab", "@@@") & "]", "[" & Format$("ab", "!@@@") & "]"
    Debug.Print Format$("ab", ">&&&"), Format("", "@;""Empty"""), Format(Null, "@;""Missing""")
    Debug.Print Len(Format$(ChrW(&HD800), "@")), AscW(Format$(ChrW(&HD800), "@"))
    Debug.Print Format$(CDec("9007199254740993.0001"), "General Number")
    Debug.Print IsNull(Format(Null))
    On Error Resume Next
    Debug.Print Format$(Null)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Format(1, FirstWeekOfYear:=4)
    Debug.Print Err.Number
End Sub
"####,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke_with_host("Run", &[], &mut AmericanEnglish)
                .unwrap()
                .immediate_output,
            [
                "23\t1234.57\t1,234.57",
                "51.25%\t1.23E+03\t$1,234.57",
                "Off\tYes\tTrue",
                "2/29/2024",
                "4:05 PM",
                "2024-02-29T04:05:06 pm",
                "Thursday, Feb 29 2024",
                "4 9 1 60",
                "hello\tMIXED CASE",
                "5,459.40\t500.00%\t001.250",
                ".125\t1.23",
                "($1,234.50)\tZero",
                "Missing",
                "[ ab]\t[ab ]",
                "AB\tEmpty\tMissing",
                "1\t-10240",
                "9007199254740993.0001",
                "True",
                "94",
                "5",
            ]
        );
    }

    #[test]
    fn integer_quotient_and_mod_follow_the_effective_integral_subtype() {
        let module = parse_module(
            r#"
Sub Check()
    Dim wide As Variant
    wide = CLng("-2147483648")
    Debug.Print VarType(CByte(12) Mod CByte(5)), VarType(Empty Mod CByte(2))
    Debug.Print VarType(8 \ 3.5), 8 \ 3.5, VarType(8.5 Mod 3), 8.5 Mod 3
    Debug.Print VarType(CCur(5.5) \ 2), CCur(5.5) \ 2, VarType(5.5 Mod CCur(2))
    Debug.Print VarType(wide \ -1&), wide \ -1&
    On Error Resume Next
    Debug.Print 5 \ 0.49
    Debug.Print Err.Number
    Err.Clear
    Debug.Print 8 Mod 32767.6
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Check", &[])
                .unwrap()
                .immediate_output,
            ["17\t2", "2\t2\t3\t2", "3\t3\t3", "5\t2147483648", "11", "6"]
        );
    }

    #[test]
    fn converts_fixed_point_values_at_integer_midpoints() {
        let module = parse_module(
            r#"
Sub Main()
    Dim inside As Variant, outside As Variant, chosen As Byte, boundary As Integer
    inside = CDec("2147483647.499999999999")
    outside = CDec("2147483647.500000000001")
    chosen = CDec("254.500000000000000000001")
    boundary = CDec("-32768.5")
    On Error Resume Next
    Debug.Print CLng(inside)
    Debug.Print Err.Number, chosen, boundary, CInt(CCur("2.5"))
    Err.Clear
    On Error GoTo 0
    Debug.Print CLng(CDec("0.5000000000000000000000000001"))
    Debug.Print CLng(CDec("-0.5000000000000000000000000001"))
    Debug.Print VarType(CCur(5) \ CDec("2.500000000000000000001")), CCur(5) \ CDec("2.500000000000000000001")
    Debug.Print CDec("10.5") Mod CCur(3)
    On Error Resume Next
    Debug.Print CLng(outside)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CCur(1) \ CDec("0.5")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            [
                "6\t255\t-32768\t2",
                "0",
                "0",
                "3\t1",
                "1",
                "6",
                "11"
            ]
        );
    }

    #[test]
    fn infers_variant_for_chained_properties_and_indexed_array_values() {
        let module = parse_module(
            r#"
Sub Main()
    Dim parent As Node, child As Node, values As Variant
    Set parent = New Node
    Set child = New Node
    Set parent.Child = child
    child.Data = CInt(32767)
    values = Array(Array(CInt(32767)))
    Debug.Print VarType(parent.Child.Data + 1), VarType(values(0)(0) + 1)
    On Error Resume Next
    Debug.Print parent.Child.FixedValue + 1
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let class = parse_module(
            r#"
Public Child As Node
Public Data As Variant
Public Property Get FixedValue() As Integer
    FixedValue = 32767
End Property
"#,
        )
        .unwrap();
        let result = module
            .load_with_classes(&[("Node", class)])
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(result.immediate_output, ["3\t3", "6"]);
    }

    #[test]
    fn uses_declared_variant_subtypes_for_bare_calls_and_object_members() {
        let module = parse_module(
            r#"
Function Amount() As Variant
    Amount = 32767
End Function
Sub Main()
    Dim source As Counter, late As Object
    Set source = New Counter
    Set late = source
    source.Field = 32767
    Debug.Print VarType(Amount + 1), VarType(source.Field + 1)
    Debug.Print VarType(source.Total + 1), VarType(late.FixedTotal + 1)
    With source
        Debug.Print VarType(.Total + 1)
    End With
    On Error Resume Next
    Debug.Print source.FixedTotal + 1
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let class = parse_module(
            r#"
Public Field As Variant
Public Property Get Total() As Variant
    Total = 32767
End Property
Public Property Get FixedTotal() As Integer
    FixedTotal = 32767
End Property
"#,
        )
        .unwrap();
        let result = module
            .load_with_classes(&[("Counter", class)])
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(result.immediate_output, ["3\t3", "3\t3", "3", "6"]);
    }

    #[test]
    fn promotes_variant_unary_and_mixed_integral_expressions() {
        let module = parse_module(
            r#"
Sub Main()
    Dim i As Integer, l As Long, v As Variant, d As Date
    i = CInt(-32768)
    v = i
    Debug.Print VarType(-v), -v, VarType((-v + True) + Empty)
    l = CLng(-2147483648#)
    v = l
    Debug.Print VarType(-v), -v, VarType(True + True), VarType(Empty + CByte(2))
    Debug.Print VarType(-Empty), VarType(Empty + CLng(2)), VarType(True + 32767)
    d = DateSerial(9999, 12, 31)
    v = d
    Debug.Print VarType(-v), -v
    On Error Resume Next
    Debug.Print -i
    Debug.Print Err.Number
    Err.Clear
    Debug.Print -d
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let output = module
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap()
            .immediate_output;
        assert_eq!(
            output,
            [
                "3\t32768\t3",
                "5\t2147483648\t2\t17",
                "2\t3\t2",
                "5\t-2958465",
                "6",
                "6",
            ]
        );
    }

    #[test]
    fn resolves_public_enum_members_across_modules_and_respects_visibility() {
        let mut main = parse_module(
            r#"
Option Explicit
Sub Main()
    Debug.Print Mode.Second, Second, VarType(Mode.First), OtherMode.First
    Debug.Print Locked.PrivateOnly
End Sub
Sub Ambiguous()
    Debug.Print First
End Sub
Sub Hidden()
    Debug.Print HiddenValue
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        let definitions = parse_module(
            r#"
Option Private Module
Global Enum Mode
    First = 20
    Second
End Enum
Private Enum Unavailable
    HiddenValue = 1000
End Enum
Enum Locked
    PrivateOnly = 3
End Enum
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        let other = parse_module("Public Enum OtherMode\nFirst = 7\nEnd Enum")
            .unwrap()
            .load()
            .unwrap();
        let mut project = std::collections::BTreeMap::from([
            ("Definitions".into(), definitions),
            ("Other".into(), other),
        ]);
        let result = main
            .invoke_with_project("Main", &[], &mut project, &mut crate::host::NoHost)
            .unwrap();
        assert_eq!(result.immediate_output, ["21\t21\t3\t7", "3"]);
        for (name, expected) in [
            ("Ambiguous", "Ambiguous VBA enum member"),
            ("Hidden", "Variable not defined"),
        ] {
            let error = main
                .invoke_with_project(name, &[], &mut project, &mut crate::host::NoHost)
                .unwrap_err();
            assert_eq!(error.number, 35);
            assert!(error.message.contains(expected));
        }
    }

    #[test]
    fn resolves_unqualified_public_slots_including_byref_and_ambiguity() {
        let mut main = parse_module(
            r#"
Option Explicit
Sub Run()
    Counter = Counter + Rate
    Advance Counter
    Advance Store.Counter
    Call Advance((Store.Counter))
    Items(1) = Counter
    Debug.Print Store.Counter, Store.Items(1)
    Shadow
End Sub
Private Sub Advance(ByRef target As Long)
    target = target + 1
End Sub
Private Sub Shadow()
    Dim Counter As Long
    Counter = 99
    Debug.Print Counter, Store.Counter
End Sub
Sub Hidden()
    Debug.Print Secret
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        let store = parse_module("Public Counter As Long\nPublic Const Rate As Long = 2\nPublic Items(1 To 2) As Long\nPrivate Secret As Long")
            .unwrap().load().unwrap();
        let mut modules = std::collections::BTreeMap::from([("Store".into(), store)]);
        let result = main
            .invoke_with_project("Run", &[], &mut modules, &mut crate::host::NoHost)
            .unwrap();
        assert_eq!(result.immediate_output, ["4\t4", "99\t4"]);
        let denied = main
            .invoke_with_project("Hidden", &[], &mut modules, &mut crate::host::NoHost)
            .unwrap_err();
        assert_eq!(denied.number, 35);
        modules.insert(
            "Other".into(),
            parse_module("Public Counter As Long")
                .unwrap()
                .load()
                .unwrap(),
        );
        let ambiguous = main
            .invoke_with_project("Run", &[], &mut modules, &mut crate::host::NoHost)
            .unwrap_err();
        assert_eq!(ambiguous.number, 35);
        assert!(ambiguous.message.contains("counter"));
    }

    #[test]
    fn resolves_standard_module_calls_and_preserves_module_state() {
        let source = r#"
Attribute VB_Name = "MainModule"
Option Compare Binary
Sub Main()
    Debug.Print Store.NextValue(), NextValue(), "A" = "a"
    Store.PublicCount = Store.PublicCount + Store.Increment
    Store.Values(2) = Store.PublicCount
    Debug.Print Store.PublicCount, Store.Values(2)
    Store.Held = CInt(32767)
    Debug.Print Store.Held + 1, Store.VariantLimit() + 1
End Sub
Sub Forbidden()
    On Error Resume Next
    Debug.Print Store.PrivateValue()
End Sub
Public Function Seed() As Long
    Seed = 1
End Function
"#;
        let helper = r#"
Option Compare Text
Private count As Long
Public PublicCount As Long
Public Const Increment As Long = 5
Public Values(1 To 2) As Long
Public Held As Variant
Public Function VariantLimit() As Variant
    VariantLimit = CInt(32767)
End Function
Public Function NextValue() As Long
    If "A" = "a" Then count = count + MainModule.Seed()
    NextValue = count + PrivateValue()
End Function
Private Function PrivateValue() As Long
    PrivateValue = 10
End Function
"#;
        let mut entry = parse_module(source).unwrap().load().unwrap();
        let mut project = std::collections::BTreeMap::from([(
            "Store".into(),
            parse_module(helper).unwrap().load().unwrap(),
        )]);
        for (expected, field) in [("11\t12\tFalse", "5\t5"), ("13\t14\tFalse", "10\t10")] {
            let output = entry
                .invoke_with_project("Main", &[], &mut project, &mut crate::host::NoHost)
                .unwrap()
                .immediate_output;
            assert_eq!(output, [expected, field, "32768\t32768"]);
        }
        let error = entry
            .invoke_with_project("Forbidden", &[], &mut project, &mut crate::host::NoHost)
            .unwrap_err();
        assert_eq!(error.number, 35);
    }

    #[test]
    fn command_returns_only_the_macro_startup_arguments_supplied_by_its_host() {
        struct Startup<'a>(&'a str);

        impl crate::Host for Startup<'_> {
            fn command_arguments(&self) -> Option<&str> {
                Some(self.0)
            }
        }

        let mut session = parse_module(
            r#"
Option Explicit
Sub Probe()
    Debug.Print "[" & Command & "]", Command$() = Command(), VBA.Command = Command
    Debug.Print VBA.Interaction.Command$ = Interaction.Command(), VarType(Command)
    On Error Resume Next
    Debug.Print Command(1)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        let text = "  --name \"帳票 A\"  ";
        let result = session
            .invoke_with_host("Probe", &[], &mut Startup(text))
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                format!("[{text}]\tTrue\tTrue"),
                "True\t8".to_string(),
                "450".to_string(),
            ]
        );
        let result = session
            .invoke_with_host("Probe", &[], &mut Startup(""))
            .unwrap();
        assert_eq!(
            result.immediate_output,
            ["[]\tTrue\tTrue", "True\t8", "450"]
        );
        assert_eq!(session.invoke("Probe", &[]).unwrap_err().number, 35);
    }

    #[test]
    fn choose_and_switch_evaluate_arguments_and_preserve_selected_values() {
        let source = r#"
Sub Main()
    Debug.Print Choose(2.5, "one", "two", "three"), IsNull(Choose(4, "one", "two"))
    Debug.Print Switch(False, 1, True, CCur(2.25), True, "later")
    Debug.Print IsNull(Switch(False, 1)), VarType(Switch(True, CCur(2.25)))
    On Error Resume Next
    Debug.Print Choose(1, 42, 1 / 0)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Switch(True, 42, False, 1 / 0)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Switch(True, 42, False)
    Debug.Print Err.Number
End Sub
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            ["two\tTrue", "2.25", "True\t6", "11", "11", "5"]
        );
    }

    #[test]
    fn vba_irr_and_rate_converge_from_positive_and_negative_guesses() {
        let module = parse_module(r#"
Option Explicit
Sub Main()
    Dim flows(-1 To 1) As Double
    flows(-1) = -100
    flows(1) = 121
    Debug.Print Round(IRR(flows), 9), Round(VBA.Rate(NPer:=2, Pmt:=0, PV:=-100, FV:=121), 9)
    flows(1) = 81
    Debug.Print Round(IRR(Guess:=-0.25, Values:=flows), 9), Round(Rate(2, 0, -100, 81, Guess:=-0.25), 9)
    flows(0) = 230
    flows(1) = -132
    Debug.Print Round(IRR(flows, 0.05), 9), Round(IRR(flows, 0.22), 9)
    Debug.Print Round(Rate(5, Pmt(0.25, 5, 100, Type:=1), 100, Type:=1), 9), Round(Rate(10, -10, 100), 9)
    On Error Resume Next
    Debug.Print IRR(flows, -1)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Rate(-2, -10, 100)
    Debug.Print Err.Number
    Err.Clear
    flows(-1) = 100
    flows(1) = 132
    Debug.Print IRR(flows)
    Debug.Print Err.Number
End Sub
"#).unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "0.1\t0.1",
                "-0.1\t-0.1",
                "0.1\t0.2",
                "0.25\t0",
                "5",
                "5",
                "5"
            ]
        );
    }

    #[test]
    fn vba_ddb_depreciates_the_opening_balance_down_to_salvage() {
        let module = parse_module(r#"
Option Explicit
Sub Main()
    Debug.Print DDB(1000, 100, 5, 1), Round(DDB(1000, 100, 5, 2), 9), Round(DDB(1000, 100, 5, 5), 9)
    Debug.Print DDB(Factor:=1, Period:=1, Life:=5, Salvage:=100, Cost:=1000), VBA.DDB(1000, 600, 2, 1), DDB(1000, 600, 2, 2)
    Debug.Print Round(DDB(1000, 100, 5, 1.5), 9), DDB(1000, 100, 1E12, 1E12) > 0, TypeName(DDB(100, 0, 1, 1))
    On Error Resume Next
    Debug.Print DDB(1000, 100, 5, 6)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print DDB(1000, 100, 5, 1, Factor:=0)
    Debug.Print Err.Number
End Sub
"#).unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "400\t240\t29.6",
                "200\t400\t0",
                "309.838667697\tTrue\tDouble",
                "5",
                "5"
            ]
        );
    }

    #[test]
    fn vba_ipmt_and_ppmt_partition_payments_at_both_due_dates() {
        let module = parse_module(r#"
Option Explicit
Sub Main()
    Debug.Print IPmt(0.1, 1, 2, 100), Round(PPmt(0.1, 1, 2, 100), 8)
    Debug.Print Round(IPmt(0.1, 2, 2, 100), 8), Round(PPmt(0.1, 2, 2, 100), 8)
    Debug.Print IPmt(0.1, 1, 2, 100, Type:=1), Round(PPmt(PV:=100, NPer:=2, Per:=1, Rate:=0.1, Due:=1), 8)
    Debug.Print Round(VBA.IPmt(0.1, 2, 2, 100, Due:=1), 8), PPmt(0, 2, 2, 100), TypeName(IPmt(0.1, 1, 2, 100))
    On Error Resume Next
    Debug.Print PPmt(0.1, 3, 2, 100)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print IPmt(0.1, 1, 2, 100, Due:=2), IPmt(0.1, 1, 2, 100, Due:=-2)
    Debug.Print Err.Number
End Sub
"#).unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "-10\t-47.61904762",
                "-5.23809524\t-52.38095238",
                "0\t-52.38095238",
                "-4.76190476\t-50\tDouble",
                "5",
                "0\t0",
                "0"
            ]
        );
    }

    #[test]
    fn vba_mirr_discounts_outflows_and_reinvests_inflows_without_intermediate_overflow() {
        let module = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim flows(-2 To 0) As Double
    flows(-2) = -100
    flows(-1) = -110
    flows(0) = 242
    Debug.Print Round(MIRR(Reinvest_Rate:=0.2, Values:=flows, Finance_Rate:=0.1), 10)
    flows(-1) = 55
    flows(0) = 55
    Debug.Print Round(VBA.MIRR(flows, 0.1, 0.2), 10), TypeName(MIRR(flows, 0.1, 0.2))
    flows(-2) = -1E300
    flows(-1) = 1E300
    flows(0) = 0
    Dim rate As Double
    rate = MIRR(flows, 0, 1E100)
    Debug.Print rate > 1E49 And rate < 1E51
    On Error Resume Next
    Debug.Print MIRR(flows, 0.1, -1)
    Debug.Print Err.Number
    Err.Clear
    flows(-2) = 100
    Debug.Print MIRR(flows, 0.1, 0.1)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print MIRR(Array(-100, 100), 0.1, 0.1)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["0.1", "0.1\tDouble", "True", "5", "5", "13"]
        );
    }

    #[test]
    fn vba_depreciation_and_npv_bind_periods_and_typed_cash_flows() {
        let module = parse_module(r#"
Option Explicit
Sub Main()
    Dim flows(-2 To 0) As Double, matrix(1 To 2, 1 To 2) As Double
    flows(-2) = -100
    flows(-1) = 50
    flows(0) = 100
    Debug.Print SLN(1000, 100, 5), SYD(Period:=1, Life:=5, Salvage:=100, Cost:=1000), SYD(1000, 100, 5, 5)
    Debug.Print Round(VBA.NPV(Values:=flows, Rate:=0.25), 8), NPV(0, flows), TypeName(SLN(1000, 100, 5))
    On Error Resume Next
    Debug.Print SYD(1000, 100, 5, 6)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print NPV(-1, flows)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print NPV(0, matrix)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print NPV(0, Array(-100, 100))
    Debug.Print Err.Number
End Sub
"#).unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["180\t300\t60", "3.2\t50\tDouble", "5", "5", "5", "13"]
        );
    }

    #[test]
    fn vba_financial_functions_bind_named_arguments_and_balance_cash_flows() {
        let module = parse_module(r#"
Option Explicit
Sub Main()
    Debug.Print FV(0, 12, -100, -250), PV(0, 12, -100, 250), Pmt(0, 12, 1200), NPer(0, -100, 1200)
    Debug.Print Round(VBA.FV(0.1, 2, -100, Type:=1), 8), Round(PV(FV:=231, Pmt:=-100, NPer:=2, Rate:=0.1, Due:=1), 8)
    Debug.Print Round(NPer(0.1, Pmt(0.1, 4.5, 100), 100), 8), Round(FV(1E-12, 10, -1), 8), TypeName(Pmt(0.1, 4.5, 100))
    Debug.Print Round(PV(0.25, 2, -5, 100, -2), 8), Round(Pmt(0.25, 2, 100, 0, 2), 8), Round(NPer(0.25, -70, 100, 0, -2), 8)
    On Error Resume Next
    Debug.Print Pmt(0.01, 0, 100)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print FV(0.25, 2, -5, 100, Due:=2), FV(0.25, 2, -5, 100, Due:=-2)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print PV(Null, 10, -100)
    Debug.Print Err.Number
End Sub
"#).unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "1450\t950\t-100\t12",
                "231\t0",
                "4.5\t10\tDouble",
                "-55\t-55.55555556\t1.50787345",
                "5",
                "-142.1875\t-142.1875",
                "0",
                "94"
            ]
        );
    }

    #[test]
    fn evaluates_math_intrinsics_and_reports_domain_and_overflow_errors() {
        let source = r#"
Sub Main()
    Debug.Print VBA.Sqr(number:="9"), Sin(0), Cos(0), Tan(0), Atn(0)
    Debug.Print Exp(0), Log(1), VarType(Sqr(4))
    Debug.Print IsNumeric("459.95"), IsNumeric("45 Help"), IsNumeric(#1/1/2024#), IsNumeric(CDec(1))
    On Error Resume Next
    Debug.Print Sqr(-1)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Log(0)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Exp(710)
    Debug.Print Err.Number
End Sub
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "3\t0\t1\t0\t0",
                "1\t0\t5",
                "True\tFalse\tFalse\tTrue",
                "5",
                "5",
                "6"
            ]
        );
    }

    #[test]
    fn binary_string_search_accepts_unpaired_units_and_reports_byte_positions() {
        let source = r#"
Option Compare Binary
Sub Main()
    Dim raw As String
    raw = "A" & ChrW(&HD800&) & "B"
    Debug.Print InStr(raw, ChrW(&HD800&)), InStrRev(raw, ChrW(&HD800&)), InStrB(raw, "B")
    Debug.Print VBA.InStrB(Arg1:=1, Arg2:="A" & ChrW(&H3042&), Arg3:=ChrW(&H4200&), Compare:=vbBinaryCompare)
    Debug.Print InStrB(3, "abc", ""), InStrB(7, "abc", ""), IsNull(InStrB(Null, "a"))
    Debug.Print InStrB(1, "abC", "c", vbTextCompare)
    On Error Resume Next
    Debug.Print InStrB(0, "abC", "c")
    Debug.Print Err.Number
End Sub
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            ["2\t2\t5", "2", "3\t0\tTrue", "5", "5"]
        );
    }

    #[test]
    fn instr_explicit_locale_overrides_option_compare_and_the_host() {
        let module = parse_module(
            r#"
Option Compare Binary
Sub Main()
    Dim dotless As String
    dotless = ChrW(&H131)
    Debug.Print InStr(1, "aI", dotless), InStr(1, "aI", dotless, &H41F), InStr(1, "aI", dotless, &H409)
    Debug.Print VBA.InStrB(1, "aI", dotless, &H41F), InStr(1, "aI", "i", &H409)
    On Error Resume Next
    Debug.Print InStr(1, "aI", dotless, &H7FFFFFFF)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(result.immediate_output, ["0\t2\t0", "3\t2", "5"]);
    }

    #[test]
    fn searches_and_replaces_strings_at_vba_positions() {
        let source = r#"
Sub Main()
    Debug.Print InStr("a😀B", "B"), InStr(2, "abcabc", "a"), InStr(, "abc", "c")
    Debug.Print InStr(1, "aÉ", "é", vbTextCompare), InStr("aÉ", "é")
    Debug.Print InStrRev("aaaa", "aa"), InStrRev("aaaa", "aa", 3), InStrRev("aaa", "aa", compare:=vbTextCompare)
    Debug.Print InStrRev("a😀B", "😀", 3), InStrRev("a😀B", "😀", 2)
    Debug.Print InStr(2, "abc", ""), InStrRev("abc", ""), IsNull(InStr(Null, "x"))
    Debug.Print Replace("abcABC", "a", "*", 2, 1, vbTextCompare)
    Debug.Print Replace("abcabc", "a", "", count:=1), Replace("abc", "x", "*", 9), Replace("abc", "b", "*", 2, 0)
    Debug.Print Join(Split("redXgreenxblue", "x", 2, vbTextCompare), "|")
    Debug.Print StrComp("abc", "ABC"), StrComp("abc", "ABC", vbTextCompare), IsNull(StrComp(Null, "abc"))
    Debug.Print UCase$("café"), LCase(string:="ÄBC"), IsNull(UCase(Null))
    On Error Resume Next
    Debug.Print InStr(0, "abc", "a")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Replace(Null, "x", "y")
    Debug.Print Err.Number
End Sub
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "4\t4\t3",
                "2\t0",
                "3\t2\t2",
                "2\t0",
                "2\t3\tTrue",
                "bc*BC",
                "bcabc\t\tbc",
                "red|greenxblue",
                "1\t0\tTrue",
                "CAFÉ\täbc\tTrue",
                "5",
                "94"
            ],
        );
    }

    #[test]
    fn splits_and_joins_binary_string_arrays() {
        let source = r#"
Option Base 1
Sub Main()
    Dim parts() As String
    parts = Split(limit:=2, expression:="a::b::c", delimiter:="::")
    Debug.Print Join(parts, "|"), LBound(arrayname:=parts), UBound(dimension:=1, arrayname:=parts)
    Debug.Print TypeName(Split("a,b", ",")), LBound(Split("", ",")), UBound(Split("", ","))
    Debug.Print UBound(Split("abc", ",", 0))
    Debug.Print Join(VBA.Array("a", "b")), Join(Split("abc", ""), "|")
    parts = Filter(Split("A,b,abc", ","), "a", compare:=vbTextCompare)
    Debug.Print Join(parts, "|"), LBound(parts), UBound(parts)
    Debug.Print Join(Filter(VBA.Array("ax", "bc"), "a", False)), UBound(Filter(parts, "z"))
End Sub
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "a|b::c\t0\t1",
                "String()\t0\t-1",
                "-1",
                "a b\tabc",
                "A|abc\t0\t1",
                "bc\t-1",
            ]
        );
    }

    #[test]
    fn resolves_module_and_local_constants_in_array_bounds_and_optional_arguments() {
        let source = r#"
Option Explicit
Private Const Lower As Long = -2, Upper As Long = Lower + 5
Private Const Caption = "ibis"
Sub Main()
    Const Upper As Long = 8
    Dim values(Lower To Upper) As Long
    Debug.Print LBound(values), UBound(values), Caption
    SetValue
End Sub
Sub SetValue(Optional ByVal amount As Long = Upper)
    Debug.Print amount
End Sub
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(result.immediate_output, ["-2\t8\tibis", "3"]);
        let source = "Const N As Long = 2\nSub Main()\nN = 9\nEnd Sub";
        let error = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap_err();
        assert!(error.message.contains("Assignment to a VBA constant"));
        assert!(parse_module(r#"Const N = Len("a")"#).is_err());
    }

    #[test]
    fn manages_vba_arrays_with_module_and_explicit_bounds() {
        let source = include_str!("../tests/fixtures/array_bounds.bas");
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("ArrayBounds", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "True\tLong()\t8195",
                "1\t4\t21\t0",
                "0",
                "123400\t-2\t2",
                "9",
                "0\tTrue",
                "1\ty",
                "0\t3\t8204",
                "0\t-1",
                "ok\t8200"
            ]
        );
    }

    #[test]
    fn preserves_the_last_dimension_without_losing_values_on_invalid_resize() {
        let source = include_str!("../tests/fixtures/array_preserve.bas");
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("ArrayPreserve", &[])
            .unwrap();
        assert_eq!(result.immediate_output, ["8\t0", "9\t1\t5", "9", "9"]);
    }

    #[test]
    fn binds_named_arguments_with_defaults_byref_and_source_evaluation_order() {
        let source = r#"
Option Explicit
Private log As String
Sub Main()
    Dim current As Long
    current = 10
    Call Bump(amount:=Probe("A"), target:=current)
    Bump target:=current
    Debug.Print current, log
    Debug.Print Combine(right:=Probe("B"), left:=Probe("C"))
    Debug.Print log
    On Error Resume Next
    Bump missing:=current
    Debug.Print Err.Number
End Sub
Sub Bump(target As Long, Optional ByVal amount As Long = 3)
    target = target + amount
End Sub
Function Combine(ByVal left As Long, ByVal right As Long) As Long
    Combine = left + right
End Function
Function Probe(ByVal marker As String) As Long
    log = log & marker
    Probe = 2
End Function
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(result.immediate_output, ["15\tA", "4", "ABC", "448"]);
    }

    #[test]
    fn raises_signed_custom_errors_and_exposes_their_details_to_the_caller() {
        let source = r#"
Option Explicit
Sub Main()
    On Error Resume Next
    Call Probe()
    Debug.Print Err.Number, Err.Source, Err.Description, Err.HelpFile, Err.HelpContext
    Err.Raise 514
    Debug.Print Err.Number, Err.Source, Err.Description, Err.HelpContext
    Err.Clear
    Err.Raise 28
    Debug.Print Err.Number, Err.Description, Err.HelpFile, Err.HelpContext
    Err.Clear
    Call Err.Raise(6, , "custom overflow")
    Debug.Print Err.Number, Err.Description
    Err.Clear
    Err.Raise 70000
    Debug.Print Err.Number
    Err.Clear
    Err.Raise Description:="named", Number:=516
    Debug.Print Err.Number, Err.Description
    Err.Raise Value:=1
    Debug.Print Err.Number
End Sub
Sub Probe()
    Err.Raise vbObjectError + 513, "Probe.Source", "invalid input", "probe.chm", 42
End Sub
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "-2147220991\tProbe.Source\tinvalid input\tprobe.chm\t42",
                "514\tProbe.Source\tinvalid input\t42",
                "28\tOut of stack space\t\t0",
                "6\tcustom overflow",
                "5",
                "516\tnamed",
                "448",
            ]
        );
    }

    #[test]
    fn like_matches_binary_patterns_and_reports_reached_invalid_patterns() {
        let source = r###"
Option Explicit
Option Compare Binary
Sub Main()
    Debug.Print "A2-日本" Like "[A-Z]#-?*"
    Debug.Print "a2" Like "[A-Z]#", "*" Like "[*]", "-" Like "[a-]"
    Debug.Print "" Like "[]", "abc" Like "*[]", "c" Like "[!a-b]"
    Debug.Print "prefix-suffix" Like "pre*fix*suff?x", "prefix" Like "*x."
    Debug.Print 42 Like "##", IsNull(Null Like "*")
    On Error Resume Next
    Debug.Print "A" Like "B[z-a]", Err.Number
    Debug.Print "B" Like "*[z-a]"
    Debug.Print Err.Number
    Err.Clear
    Debug.Print "B" Like "[B"
    Debug.Print Err.Number
End Sub
"###;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "True",
                "False\tTrue\tTrue",
                "True\tTrue\tTrue",
                "True\tFalse",
                "True\tTrue",
                "False\t0",
                "93",
                "93"
            ]
        );
        assert!(parse_module("Option Compare Binary\nOption Compare Binary\n").is_err());
        assert!(parse_module("Option Compare Text\n").is_ok());
        assert!(parse_module("Option Compare Database\n").is_err());
    }

    #[test]
    fn select_case_evaluates_once_and_short_circuits_matching_clauses() {
        let module = parse_module(
            r#"
Option Explicit
Private times As Long
Sub Main()
    Select Case Probe()
        Case Is < 0
            Debug.Print "negative"
        Case 0, 1 To 4, 1 / 0
            Dim hits As Long
            hits = hits + 1
            Select Case "pear"
                Case "orange" To "plum": Debug.Print "fruit"
                Case Else: Debug.Print "bad range"
            End Select
        Case Else: Debug.Print "bad case"
    End Select
    Select Case Null
        Case 1 / 0: Debug.Print "bad null case"
        Case Else: Debug.Print hits, times
    End Select
    Select Case 10
        Case >= 10: Debug.Print "comparison"
    End Select
End Sub
Function Probe() As Long
    times = times + 1
    Probe = 4
End Function
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(result.immediate_output, ["fruit", "1\t1", "comparison"]);
    }

    #[test]
    fn select_case_propagates_loop_exits_and_rejects_misordered_case_else() {
        let module = parse_module(
            r#"
Sub Run()
    Do
        Select Case 1
            Case 1: Exit Do
        End Select
    Loop
    Debug.Print "exited"
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Run", &[])
                .unwrap()
                .immediate_output,
            ["exited"]
        );
        assert!(
            parse_module("Sub Run()\nSelect Case 1\nCase Else\nCase 1\nEnd Select\nEnd Sub")
                .is_err()
        );
    }

    #[test]
    fn binds_omitted_optional_parameters_without_aliasing_the_caller() {
        let module = parse_module(
            r#"
Sub Main()
    Dim actual As Long
    Debug.Print FormatProbe(, , "provided")
    Debug.Print FormatProbe(Empty, actual)
    Debug.Print actual
    Report , "provided"
End Sub
Function FormatProbe(Optional first As Variant, Optional number As Long = 40 + 2, Optional tail As String) As String
    FormatProbe = IsMissing(first) & "|" & number & "|" & tail
    number = 11
End Function
Sub Report(Optional value As Variant, Optional label As String)
    Debug.Print IsMissing(value), label
End Sub
Sub Invalid()
    ReportRequired
End Sub
Sub ReportRequired(value As Long)
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(
            session.invoke("Main", &[]).unwrap().immediate_output,
            ["True|42|provided", "False|0|", "11", "True\tprovided"]
        );
        assert_eq!(session.invoke("Invalid", &[]).unwrap_err().number, 449);
        assert!(parse_module("Sub Invalid(Optional a, required)\nEnd Sub").is_err());
        assert!(parse_module("Sub Invalid(Optional a = ActiveSheet)\nEnd Sub").is_err());
    }

    #[test]
    fn compares_equivalence_and_implication_with_vba_precedence_and_null_rules() {
        let project = parse_module(
            r#"
Sub Main()
    Debug.Print 10 Eqv 8, 8 Imp 10, False Imp False
    Debug.Print Null Eqv True, False Imp Null, Null Imp True
    Debug.Print True Imp Null, Null Imp False, Null Imp 5, 5 Imp Null
    Debug.Print False Imp True Eqv False, True Eqv True Xor True
    Debug.Print VarType(True Eqv 1), VarType(8& Imp 10)
End Sub
"#,
        )
        .unwrap();
        let result = project.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "-3\t-1\tTrue",
                "Null\tTrue\tTrue",
                "Null\tNull\t5\t-6",
                "True\tFalse",
                "2\t3"
            ],
        );
    }

    #[test]
    fn handles_numeric_null_logical_operations_without_losing_their_subtypes() {
        let module = parse_module(
            r#"
Sub Main()
    Debug.Print Null And 0, 0& And Null, TypeName(CByte(0) And Null)
    Debug.Print 1 And Null, Null Or False, Null Or True, Null Or 4&
    Debug.Print TypeName(Null Or 4&), CDec(0.5) And Null
    On Error Resume Next
    Debug.Print Null Xor "not a number"
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["0\t0\tByte", "Null\tNull\tTrue\t4", "Long\t0", "13"]
        );
        #[cfg(target_pointer_width = "64")]
        {
            let result = parse_module(
                r#"
Sub Main()
    Dim wide As LongLong
    wide = 9007199254740993^
    Debug.Print Null Imp wide, wide Imp Null, TypeName(Null Or wide)
End Sub
"#,
            )
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
            assert_eq!(
                result.immediate_output,
                ["9007199254740993\t-9007199254740994\tLongLong"]
            );
        }
    }

    #[test]
    fn slices_vba_strings_with_one_based_offsets_and_optional_length() {
        let module = parse_module(
            r#"
Sub Main()
    Debug.Print Left("日本語", 2), Right("日本語", 2)
    Debug.Print VBA.Mid("日本語", 2), Mid("日本語", 2, 1)
    Debug.Print Left("abc", 0), Right("abc", 50), Mid("abc", 4)
    Debug.Print IsNull(Left(Null, 2)), Mid("A😀B", 2, 2)
    On Error Resume Next
    Debug.Print Mid("abc", 0)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Right("abc", -1)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["日本\t本語", "本語\t本", "\tabc\t", "True\t😀", "5", "5"]
        );
    }

    #[test]
    fn measures_vba_string_units_and_declared_numeric_storage() {
        let module = parse_module(
            r#"
Sub Main()
    Dim i As Integer, n As Long, d As Double, b As Boolean, v As Variant
    i = 123
    v = i
    Debug.Print Len(i), LenB(n), Len(d), Len(b), Len(v)
    Debug.Print Len("日本"), VBA.LenB("日本"), Len("A😀B"), LenB("A😀B")
    Debug.Print Len(Empty), IsNull(Len(Null)), VarType(Len("abc"))
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["2\t4\t8\t2\t3", "2\t4\t4\t8", "0\tTrue\t3",]
        );
    }

    #[test]
    fn rounds_vba_integral_parts_with_scalar_subtypes_and_errors() {
        let module = parse_module(
            r#"
Sub Main()
    Debug.Print Int(8.4), Int(-8.4), Fix(-8.4), VBA.Fix(Number:="-8.4")
    Debug.Print VarType(Int(1)), VarType(Fix(1&)), VarType(Int(1.5))
    Debug.Print Int(Empty), Fix(True), IsNull(Int(Null))
    On Error Resume Next
    Debug.Print Fix("invalid")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["8\t-9\t-8\t-8", "2\t3\t5", "0\t-1\tTrue", "13"]
        );
    }

    #[test]
    fn converts_vba_unicode_codes_and_reports_invalid_arguments() {
        let module = parse_module(
            r#"
Sub Main()
    Debug.Print AscW("日本"), VBA.ChrW(26085), AscW("😀")
    Debug.Print AscW(ChrW(-1)), AscW(ChrW(65535)), Len(ChrW(0))
    On Error Resume Next
    Debug.Print AscW("")
    Debug.Print Err.Number
    Debug.Print ChrW(65536)
    Debug.Print Err.Number
    Debug.Print AscW(Null)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["26085\t日\t-10179", "-1\t-1\t1", "5", "5", "94"]
        );
    }

    #[test]
    fn yearless_date_parsing_uses_the_same_host_clock_as_date() {
        struct CalendarClock(i32);

        impl crate::Host for CalendarClock {
            fn local_clock(&self) -> (i32, f64) {
                (self.0, 23.)
            }

            fn comparison_locale(&self) -> Option<&str> {
                Some("en-US")
            }
        }

        let mut session = parse_module(
            r#"
Sub Probe()
    Dim parsed As Date
    parsed = "January 23"
    Debug.Print Year(Date), Year(parsed), Year(CDate("Jan 23"))
    Debug.Print Hour(DateValue("January 23 18:30")), Year(DateValue("January 23 18:30"))
    Debug.Print IsDate("January 23"), parsed = "January 23", "January 23" = parsed
    Debug.Print Year(CDate("January 23 2031")), IsDate("totally invalid")
End Sub
Sub HijriProbe()
    Calendar = vbCalHijri
    Debug.Print Year(Date), Year(DateValue("1 Ramadan")), IsDate("1 Ramadan")
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        for year in [2096, 2100] {
            let day = crate::date::from_parts(year, 6, 1, None, 2029).unwrap() as i32;
            let result = session
                .invoke_with_host("Probe", &[], &mut CalendarClock(day))
                .unwrap();
            assert_eq!(
                result.immediate_output,
                [
                    format!("{year}\t{year}\t{year}"),
                    format!("0\t{year}"),
                    "True\tTrue\tTrue".to_string(),
                    "2031\tFalse".to_string(),
                ]
            );
        }
        let day = crate::date::from_parts(2024, 1, 1, None, 2029).unwrap() as i32;
        let result = session
            .invoke_with_host("HijriProbe", &[], &mut CalendarClock(day))
            .unwrap();
        assert_eq!(result.immediate_output, ["1445\t1445\tTrue"]);
    }

    #[test]
    fn rnd_retains_project_state_and_repeats_a_negatively_seeded_sequence() {
        struct FixedClock;
        impl crate::Host for FixedClock {
            fn local_clock(&self) -> (i32, f64) {
                (45_000, 123.)
            }
        }
        let mut program = parse_module(
            r#"
Option Explicit
Sub ReadNext()
    Dim rolled As Single
    rolled = Rnd
    Debug.Print CLng(rolled * 16777216#), Rnd(Number:=0) = rolled
End Sub
Sub Probe()
    Dim first As Single, second As Single
    Debug.Print CLng(VBA.Rnd(-1) * 16777216#)
    Randomize 42
    first = Rnd
    second = Rnd
    Debug.Print VarType(first), first >= 0 And first < 1, first <> second
    first = Rnd(-1)
    Randomize 42
    Debug.Print Rnd = second, CLng(Rnd(0) * 16777216#)
    first = Rnd(-1)
    Randomize 42
    first = Rnd
    Debug.Print Rnd = second
    Randomize: Debug.Print Rnd >= 0
    On Error Resume Next
    first = Rnd(Null)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        let read = |program: &mut crate::Session, name| {
            program
                .invoke_with_host(name, &[], &mut FixedClock)
                .unwrap()
                .immediate_output
        };
        assert_eq!(read(&mut program, "ReadNext"), ["11837123\tTrue"]);
        assert_eq!(read(&mut program, "ReadNext"), ["8949370\tTrue"]);
        assert_eq!(
            read(&mut program, "Probe"),
            [
                "3758214",
                "4\tTrue\tTrue",
                if cfg!(target_os = "macos") {
                    "False\t5584177"
                } else {
                    "False\t15230513"
                },
                "True",
                "True",
                "94"
            ]
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn numeric_randomize_uses_the_mac_excel_seed_sequence() {
        let probe = parse_module(
            r#"
Sub Probe()
    Dim reset As Single
    reset = Rnd(-1)
    Randomize 42.5
    Debug.Print CLng(Rnd * 16777216#)
    reset = Rnd(-1)
    Randomize 42.1
    Debug.Print CLng(Rnd * 16777216#), CLng(Rnd(0) * 16777216#)
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Probe", &[])
        .unwrap();
        assert_eq!(probe.immediate_output, ["5584177", "10039857\t10039857"]);
    }

    #[test]
    fn reads_local_calendar_and_timer_from_one_clock_contract() {
        struct FixedClock;
        impl crate::Host for FixedClock {
            fn local_clock(&self) -> (i32, f64) {
                (45_000, 45_296.5)
            }
        }
        let source = r#"
Option Explicit
Sub Main()
    Debug.Print VarType(Date), VarType(Time), VarType(Now), VarType(Timer)
    Debug.Print CDbl(VBA.Date), Hour(VBA.Time), Minute(Time), Second(Time)
    Debug.Print DateValue(Now) = Date, Format$(TimeValue(Now), "hh:nn:ss"), Timer
    Debug.Print VarType(Date$), VBA.Date$, Time$(), VBA.Time$
    Calendar = vbCalHijri
    Debug.Print VBA.Date$, VBA.Time$
    Calendar = vbCalGreg
    On Error Resume Next
    Debug.Print Now(1)
    Debug.Print Err.Number
End Sub
"#;
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke_with_host("Main", &[], &mut FixedClock)
            .unwrap();
        let timer = if cfg!(target_os = "macos") {
            "45296"
        } else {
            "45296.5"
        };
        assert_eq!(
            result.immediate_output,
            [
                "7\t7\t7\t4",
                "45000\t12\t34\t56",
                &format!("True\t12:34:56\t{timer}"),
                if cfg!(target_os = "macos") {
                    "8\t2023-03-15\t12:34:56\t12:34:56"
                } else {
                    "8\t03-15-2023\t12:34:56\t12:34:56"
                },
                if cfg!(target_os = "macos") {
                    "1444-08-23\t12:34:56"
                } else {
                    "08-23-1444\t12:34:56"
                },
                "450"
            ]
        );
    }

    #[test]
    fn reverses_a_vba_string_without_losing_code_units() {
        let module = parse_module(
            r#"
Sub Main()
    Debug.Print VBA.StrReverse(Expression:="ABC"), StrReverse("日本語"), Len(StrReverse(""))
    Debug.Print AscW(StrReverse("A" & ChrW(&HD800&))), StrReverse(123), Len(StrReverse(ChrW(0)))
    On Error Resume Next
    Debug.Print StrReverse(Null)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["CBA\t語本日\t0", "-10240\t321\t1", "94"]
        );
    }

    #[test]
    fn legacy_error_statement_evaluates_numbers_and_uses_active_handlers() {
        let module = parse_module(
            r#"
Sub Main()
    On Error GoTo recover
    Error (5 + 6)
    Exit Sub
recover:
    Debug.Print Err.Number, Err.Description
    Resume continued
continued:
    Debug.Print Err.Number
    On Error Resume Next
    Error 65536
    Debug.Print Err.Number
    Err.Clear
    Error 35
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["11\tDivision by zero", "0", "5", "35"]
        );
    }

    #[test]
    fn supports_the_string_returning_versions_of_vba_slicing_and_trimming() {
        let module = parse_module(
            r#"
Sub Main()
    Debug.Print Left$("ABC", 2), VBA.Right$("ABC", 2), Mid$("ABC", 2)
    Debug.Print LTrim$(" A "), RTrim$(" A "), Trim$(" A ")
    Debug.Print IsNull(Left(Null, 1)), IsNull(Trim(Null))
    Debug.Print "L" & Space$(Number:=2) & "R", Len(Space(0))
    On Error Resume Next
    Debug.Print Left$(Null, 1)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Trim$(Null)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Space(-1)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "AB\tBC\tBC",
                "A \t A\tA",
                "True\tTrue",
                "L  R\t0",
                "94",
                "94",
                "5"
            ]
        );
    }

    #[test]
    fn detects_inconsistent_property_parameter_lists_and_return_types() {
        let get =
            "Property Get Amount(ByVal index As Long, ParamArray rest()) As Long\nEnd Property\n";
        let valid = "Property Let Amount(ByVal index As Long, ParamArray rest(), value As Long)\nEnd Property";
        assert!(parse_module(&format!("{get}{valid}")).is_ok());
        for setter in [
            "Property Let Amount(ByVal index As Long, ParamArray rest(), value As String)",
            "Property Let Amount(ByRef index As Long, ParamArray rest(), value As Long)",
            "Property Let Amount(ByVal offset As Long, ParamArray rest(), value As Long)",
            "Property Let Amount(ByVal index As Long, ParamArray items(), value As Long)",
            "Property Let Amount(ByVal index As Long, value As Long)",
        ] {
            let error = parse_module(&format!("{get}{setter}\nEnd Property")).unwrap_err();
            assert_eq!(error.range.line, 3);
            assert!(error.message.contains("Inconsistent property declarations"));
        }
    }

    #[test]
    fn keeps_the_assigned_value_out_of_property_setter_paramarray() {
        let class = parse_module(r#"
Public Property Let Amount(ByVal label As String, ParamArray indexes() As Variant, ByVal input As Long)
    Debug.Print label, LBound(indexes), UBound(indexes), input
    If UBound(indexes) >= 0 Then indexes(0) = 99
End Property
Public Property Set Link(ParamArray indexes() As Variant, ByVal input As Object)
    Debug.Print UBound(indexes), TypeName(input)
End Property
"#).unwrap();
        let module = parse_module(
            r#"
Sub Main()
    Dim value As Probe
    Dim counter As Long
    Set value = New Probe
    counter = 6
    value.Amount("empty") = 12
    value.Amount("many", counter, 3) = 15
    Debug.Print counter
    Set value.Link(1, 2) = value
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load_with_classes(&[("Probe", class)])
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["empty\t0\t-1\t12", "many\t0\t1\t15", "99", "1\tProbe"]
        );
        for source in [
            "Property Let Bad(ParamArray indexes())\nEnd Property",
            "Property Let Bad(ParamArray indexes(), value, alsoValue)\nEnd Property",
            "Property Set Bad(ParamArray indexes(), Optional value)\nEnd Property",
        ] {
            assert!(parse_module(source).is_err(), "{source}");
        }
    }

    #[test]
    fn binds_optional_indexes_before_a_class_property_setter_value() {
        let module = parse_module(
            r#"
Sub Main()
    Dim value As Probe
    Set value = New Probe
    value.Amount = 30
    Debug.Print value.Amount
End Sub
"#,
        )
        .unwrap();
        let class = parse_module(
            r#"
Private total As Long
Public Property Get Amount(Optional index As Long = 2) As Long
    Amount = total + index
End Property
Public Property Let Amount(Optional index As Long = 3, ByVal input As Long)
    total = input * index
End Property
"#,
        )
        .unwrap();
        let mut session = module.load_with_classes(&[("Probe", class)]).unwrap();
        assert_eq!(
            session.invoke("Main", &[]).unwrap().immediate_output,
            ["92"]
        );
    }

    #[test]
    fn resume_next_handles_errors_in_the_procedure_that_enabled_it() {
        let module = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim result As Long
    result = 40
    On Error Resume Next
    If True Then
        result = 5 / 0
        Debug.Print Err.Number
        result = result + 1
    End If
    Err.Clear
    Debug.Print Err.Number
    Call Unhandled
    Debug.Print Err, result
    Call HandlesOwnError
    Debug.Print "returned"
End Sub
Sub Unhandled()
    Dim result As Long
    result = 5 / 0
    Debug.Print "unreachable"
End Sub
Sub HandlesOwnError()
    Dim result As Long
    On Error Resume Next
    result = 5 / 0
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            ["11", "0", "11\t41", "11", "returned"]
        );
    }

    #[test]
    fn goto_zero_and_execution_limits_still_propagate_errors() {
        let module = parse_module(
            r#"
Sub Main()
    On Error Resume Next
    On Error GoTo 0
    Debug.Print 5 / 0
End Sub
Sub Limit()
    On Error Resume Next
    Do
    Loop
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(session.invoke("Main", &[]).unwrap_err().number, 11);
        assert_eq!(session.invoke("Limit", &[]).unwrap_err().number, 28);
    }

    #[test]
    fn with_preserves_declared_binding_and_overflow_promotion() {
        let class = parse_module("Public Entry As Integer\nPublic Child As Node\n").unwrap();
        let module = parse_module(
            r#"
Option Explicit
Sub Run()
    Dim root As Node, late As Object, variantNode As Variant
    Set root = New Node
    root.Entry = 1
    Set root.Child = New Node
    root.Child.Entry = 2
    Set late = root
    Set variantNode = root
    On Error Resume Next
    With root
        Debug.Print 32767 + .Entry
        Debug.Print Err.Number
        Err.Clear
        With .Child
            Debug.Print 32767 + .Entry
            Debug.Print Err.Number
            Err.Clear
        End With
    End With
    With late
        Debug.Print 32767 + .Entry, VarType(32767 + .Entry)
    End With
    With variantNode
        Debug.Print 32767 + .Child.Entry, VarType(32767 + .Child.Entry)
    End With
End Sub
"#,
        )
        .unwrap();
        let result = module
            .load_with_classes(&[("Node", class)])
            .unwrap()
            .invoke("Run", &[])
            .unwrap();
        assert_eq!(result.immediate_output, ["6", "6", "32768\t3", "32769\t3"]);
    }

    #[test]
    fn with_retains_its_receiver_and_restores_it_after_nested_blocks() {
        let class = parse_module(
            "Public Number As Long\nPublic Child As Node\n\
             Private Sub Class_Terminate()\nDebug.Print Number\nEnd Sub\n",
        )
        .unwrap();
        let module = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim root As Node
    Set root = New Node
    With root
        Dim local As Long
        Set root = Nothing
        .Number = 10
        Set .Child = New Node
        With .Child
            .Number = 20
            local = .Number
        End With
        Debug.Print .Number + local
    End With
    Debug.Print "finished"
End Sub
"#,
        )
        .unwrap();
        let result = module
            .load_with_classes(&[("Node", class)])
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(result.immediate_output, ["30", "10", "20", "finished"]);
    }

    #[test]
    fn with_rejects_unqualified_members_outside_blocks_and_scalar_receivers() {
        let error = parse_module("Sub Main()\n.Value = 2\nEnd Sub\n").unwrap_err();
        assert_eq!(error.range.line, 2);

        let error = parse_module("Sub Main()\nWith 1\nEnd With\nEnd Sub\n")
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap_err();
        assert_eq!(error.number, 424);

        let error = parse_module(
            "Sub Main()\nDim item As Object\nWith item\n.Value = 2\nEnd With\nEnd Sub\n",
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Main", &[])
        .unwrap_err();
        assert_eq!(error.number, 91);
    }

    #[test]
    fn dispatches_class_property_get_let_and_set_by_assignment_kind() {
        let class = parse_module(
            r#"
Option Explicit
Private stored As Long
Private peerItem As Boxed
Public Property Let Amount(ByVal index As Long, ByVal update As Long)
    stored = update + index
End Property
Public Property Get Amount(ByVal index As Long) As Long
    Amount = stored - index
    Exit Property
End Property
Public Property Set Peer(ByVal update As Boxed)
    Set peerItem = update
End Property
Public Property Get Peer() As Boxed
    Set Peer = peerItem
End Property
"#,
        )
        .unwrap();
        let module = parse_module(
            r#"
Sub Main()
    Dim left As Boxed, right As Boxed, alias As Boxed
    Set left = New Boxed
    Set right = New Boxed
    left.Amount(2) = 40
    Debug.Print left.Amount(1), right.Amount(0)
    Set left.Peer = right
    Set alias = left.Peer
    Debug.Print alias Is right
    Set left.Peer = Nothing
    Debug.Print left.Peer Is Nothing
End Sub
"#,
        )
        .unwrap();
        let report = module
            .load_with_classes(&[("Boxed", class)])
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(report.immediate_output, ["41\t0", "True", "True"]);
        assert!(parse_module("Property Set Empty()\nEnd Property").is_err());
    }

    #[test]
    fn type_of_tests_class_references_and_nothing() {
        let class = parse_module("Public Field As Long").unwrap();
        let module = parse_module(
            r#"
Sub Run()
    Dim item As Object
    On Error Resume Next
    If TypeOf item Is ItemClass Then Debug.Print "unexpected"
    Debug.Print Err.Number
    On Error GoTo 0
    Set item = New ItemClass
    If TypeOf item Is ItemClass And TypeOf item Is Object Then Debug.Print "class"
    If TypeOf item Is OtherClass Then Debug.Print "unexpected"
    Set item = Nothing
    Dim scalar As Variant
    scalar = 42
    On Error Resume Next
    If Not (TypeOf item Is Object) Then Debug.Print "unexpected"
    Debug.Print Err.Number
    Err.Clear
    Debug.Print TypeOf scalar Is Object, Err.Number
End Sub
"#,
        )
        .unwrap();
        let mut session = module
            .load_with_classes(&[("ItemClass", class.clone()), ("OtherClass", class)])
            .unwrap();
        assert_eq!(
            session.invoke("Run", &[]).unwrap().immediate_output,
            ["91", "class", "91", "False\t0"]
        );
        assert!(parse_module("Sub Run()\nIf TypeOf Me Is Long Then Stop\nEnd Sub").is_err());
    }

    #[test]
    fn type_of_diagnoses_non_object_operands_before_execution() {
        for (declarations, operand) in [
            ("", "42"),
            ("", r#""text""#),
            ("", "1 + 2"),
            ("Dim value As Long", "value"),
            ("Dim value(1 To 2) As Long", "value(1)"),
            ("Dim values(1 To 2) As Object", "values"),
            ("Const value = 1", "value"),
        ] {
            let source = format!(
                "Sub Run()\nIf TypeOf {operand} Is Object Then Stop\n{declarations}\nEnd Sub"
            );
            let error = parse_module(&source).unwrap_err();
            assert!(error.message.starts_with("TypeOf requires"), "{source}");
            assert_eq!(&source[error.range.start..error.range.end], operand);
        }
        let source = r#"
Sub Run(ByVal receiver As Object, ByRef pending() As Variant)
    If TypeOf receiver Is Object Then Stop
    If TypeOf pending(1) Is Object Then Stop
    If TypeOf late_bound_member() Is Object Then Stop
End Sub
"#;
        assert!(parse_module(source).is_ok());
    }

    #[test]
    fn keeps_classes_alive_and_finalizes_them_across_project_module_calls() {
        let class = parse_module(
            r#"
Public Tag As String
Private Sub Class_Initialize()
    Debug.Print "initialize"
End Sub
Private Sub Class_Terminate()
    Debug.Print "terminate", Tag
End Sub
Public Function ChangeTag(ByVal newTag As String) As String
    Tag = newTag
    ChangeTag = Me.Tag
End Function
"#,
        )
        .unwrap();
        let classes = [("Tracked", class)];
        let mut helpers = parse_module(
            r#"
Public Function Make() As Tracked
    Dim created As New Tracked
    created.Tag = "created"
    Set Make = created
End Function
Public Sub Clear(ByRef receiver As Tracked)
    Set receiver = Nothing
End Sub
"#,
        )
        .unwrap()
        .load_with_classes(&classes)
        .unwrap();
        let unlinked_object = helpers.invoke("Make", &[]).unwrap().value;
        let module = parse_module(
            r#"
Option Explicit
Private retained As Tracked
Sub First()
    Set retained = Helpers.Make()
    Debug.Print retained.Tag, retained.ChangeTag("kept")
End Sub
Sub Second()
    Dim alias As Tracked
    Set alias = retained
    Helpers.Clear retained
    Debug.Print alias.Tag
    Set alias = Nothing
    Debug.Print "released"
End Sub
Sub CheckForeign(ByVal obj As Tracked)
    Debug.Print obj.Tag
End Sub
"#,
        )
        .unwrap();
        let mut entry = module.load_with_classes(&classes).unwrap();
        let error = entry
            .invoke("CheckForeign", std::slice::from_ref(&unlinked_object))
            .unwrap_err();
        assert_eq!(error.number, 91);
        let mut project = [("Helpers".into(), helpers)].into();
        assert_eq!(
            entry
                .invoke_with_project("First", &[], &mut project, &mut crate::host::NoHost)
                .unwrap()
                .immediate_output,
            ["initialize", "created\tkept"]
        );
        assert_eq!(
            entry
                .invoke_with_project("Second", &[], &mut project, &mut crate::host::NoHost)
                .unwrap()
                .immediate_output,
            ["kept", "terminate\tkept", "released"]
        );
    }

    #[test]
    fn automatically_instantiates_class_variables_fields_and_array_elements() {
        let counter = parse_module(
            r#"
Public Count As Long
Private Sub Class_Initialize()
    Debug.Print "init"
End Sub
"#,
        )
        .unwrap();
        let holder = parse_module("Public Child As New Counter\n").unwrap();
        let module = parse_module(
            r#"
Option Explicit
Private SharedCounter As New Counter
Sub Main()
    Dim unused As New Counter
    Dim localCounter As New Counter
    Dim parent As New Holder
    Dim arrayCounter() As New Counter
    Static hits As New Counter
    Set unused = Nothing
    Debug.Print "unused"
    localCounter.Count = 3
    Debug.Print localCounter.Count, localCounter Is Nothing
    Set localCounter = Nothing
    Debug.Print localCounter.Count
    parent.Child.Count = 7
    Debug.Print parent.Child.Count
    ReDim arrayCounter(-1 To 0)
    Set arrayCounter(0) = Nothing
    arrayCounter(-1).Count = 2
    Recreate arrayCounter(-1)
    Debug.Print arrayCounter(-1).Count
    ReDim Preserve arrayCounter(-1 To 1)
    Debug.Print arrayCounter(-1).Count, arrayCounter(1).Count
    hits.Count = hits.Count + 1
    SharedCounter.Count = SharedCounter.Count + 2
    Debug.Print hits.Count, SharedCounter.Count
End Sub
Private Sub Recreate(ByRef value As Counter)
    Set value = Nothing
    value.Count = 4
End Sub
"#,
        )
        .unwrap();
        let mut session = module
            .load_with_classes(&[("counter", counter), ("holder", holder)])
            .unwrap();
        let first = session.invoke("Main", &[]).unwrap();
        assert_eq!(
            first.immediate_output,
            [
                "unused", "init", "3\tFalse", "init", "0", "init", "7", "init", "init", "4",
                "init", "4\t0", "init", "init", "1\t2",
            ]
        );
        let second = session.invoke("Main", &[]).unwrap();
        assert_eq!(
            second.immediate_output.last().map(String::as_str),
            Some("2\t4")
        );
        assert_eq!(
            second
                .immediate_output
                .iter()
                .filter(|line| *line == "init")
                .count(),
            6
        );
        assert!(parse_module("Sub Main()\nDim value As New Long\nEnd Sub").is_err());
        assert!(parse_module("Sub Main(ByRef value As New Counter)\nEnd Sub").is_err());
    }

    #[test]
    fn failed_automatic_initialization_does_not_leave_a_stale_binding() {
        let broken = parse_module("Private Sub Class_Initialize()\nError 5\nEnd Sub\n").unwrap();
        let module = parse_module(
            r#"
Sub Main()
    Dim value As New Broken
    On Error Resume Next
    Debug.Print TypeName(value)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print TypeName(value)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load_with_classes(&[("broken", broken)]).unwrap();
        let output = session.invoke("Main", &[]).unwrap();
        assert_eq!(output.immediate_output, ["5", "5"]);
    }

    #[test]
    fn terminates_class_only_after_the_last_reference_is_released() {
        let class = parse_module(
            r#"
Private Sub Class_Initialize()
    Debug.Print "initialized"
End Sub
Private Sub Class_Terminate()
    Debug.Print "terminated"
End Sub
"#,
        )
        .unwrap();
        let module = parse_module(
            r#"
Sub Main()
    Dim one As Counter, two As Counter
    Set one = New Counter
    Set two = one
    Set one = Nothing
    Debug.Print "alias alive"
    Set two = Nothing
    Debug.Print "finished"
    Call Temporary
    Debug.Print "returned"
End Sub
Sub Temporary()
    Dim local As Counter
    Set local = New Counter
End Sub
"#,
        )
        .unwrap();
        let output = module
            .load_with_classes(&[("Counter", class)])
            .unwrap()
            .invoke("Main", &[])
            .unwrap()
            .immediate_output;
        assert_eq!(
            output,
            [
                "initialized",
                "alias alive",
                "terminated",
                "finished",
                "initialized",
                "terminated",
                "returned"
            ]
        );
    }

    #[test]
    fn terminates_unwound_locals_before_the_handler_and_preserves_the_triggering_error() {
        let class = parse_module(
            r#"
Public RaiseDuringCleanup As Boolean

Private Sub Class_Terminate()
    Debug.Print "released", RaiseDuringCleanup
    If RaiseDuringCleanup Then Err.Raise 6
End Sub
"#,
        )
        .unwrap();
        let module = parse_module(
            r#"
Sub Main()
    On Error Resume Next
    BreakScope False
    Debug.Print "caught", Err.Number, Err.Source
    Err.Clear
    BreakScope True
    Debug.Print "caught", Err.Number, Err.Source
End Sub

Private Sub BreakScope(ByVal raiseDuringCleanup As Boolean)
    Dim local As Counter
    Set local = New Counter
    local.RaiseDuringCleanup = raiseDuringCleanup
    Err.Raise 13, "BreakScope"
End Sub
"#,
        )
        .unwrap();
        let output = module
            .load_with_classes(&[("Counter", class)])
            .unwrap()
            .invoke("Main", &[])
            .unwrap()
            .immediate_output;
        assert_eq!(
            output,
            [
                "released\tFalse",
                "caught\t13\tBreakScope",
                "released\tTrue",
                "caught\t13\tBreakScope"
            ]
        );
    }

    #[test]
    fn terminates_objects_removed_from_collections_and_arrays_before_following_code() {
        let class = parse_module(
            r#"
Public LabelText As String
Public Owner As Collection

Private Sub Class_Terminate()
    Debug.Print "released", LabelText
    If Not Owner Is Nothing Then Debug.Print "remaining", Owner.Count
End Sub
"#,
        )
        .unwrap();
        let module = parse_module(
            r#"
Sub Main()
    Dim items As New Collection, item As Counter, values() As Counter
    Set item = New Counter
    item.LabelText = "collection"
    Set item.Owner = items
    items.Add item
    Set item = Nothing
    items.Remove 1
    Debug.Print "after remove"

    ReDim values(0 To 1)
    Set values(1) = New Counter
    values(1).LabelText = "resize"
    ReDim Preserve values(0 To 0)
    Debug.Print "after resize"

    Set values(0) = New Counter
    values(0).LabelText = "array"
    Erase values
    Debug.Print "after erase"
End Sub
"#,
        )
        .unwrap();
        let output = module
            .load_with_classes(&[("Counter", class)])
            .unwrap()
            .invoke("Main", &[])
            .unwrap()
            .immediate_output;
        assert_eq!(
            output,
            [
                "released\tcollection",
                "remaining\t0",
                "after remove",
                "released\tresize",
                "after resize",
                "released\tarray",
                "after erase"
            ]
        );
    }

    #[test]
    fn creates_typed_classes_and_isolates_fields_and_statics_per_instance() {
        let class = parse_module(
            r#"
Option Explicit
Public Total As Long
Private Hidden As Long
Private Sub Class_Initialize()
    Me.Hidden = 5
    Total = 10
End Sub
Public Function Increment(ByRef operand As Long) As Long
    Static calls As Long
    calls = calls + 1
    operand = operand + 1
    Total = Total + Me.Hidden
    Increment = calls * 100 + Total
End Function
"#,
        )
        .unwrap();
        let module = parse_module(r#"
Option Explicit
Private retained As Counter
Sub First()
    Set retained = New Counter
End Sub
Sub Main()
    Dim another As Counter, alias As Counter, operand As Long
    Set another = New Counter
    Set alias = retained
    Debug.Print alias Is retained, another Is retained
    Debug.Print alias.Increment(operand), another.Increment(operand), alias.Increment(operand), operand
    another.Total = 27
    Debug.Print another.Total, alias.Total
End Sub
Sub Forbidden()
    Debug.Print retained.Hidden
End Sub
"#).unwrap();
        let mut session = module.load_with_classes(&[("Counter", class)]).unwrap();
        session.invoke("First", &[]).unwrap();
        assert_eq!(
            session.invoke("Main", &[]).unwrap().immediate_output,
            ["True\tFalse", "115\t115\t220\t3", "27\t20",]
        );
        assert_eq!(session.invoke("Forbidden", &[]).unwrap_err().number, 438);
    }

    #[test]
    fn copies_back_compatible_object_byref_arguments_only_after_normal_return() {
        let class = parse_module("Public Count As Long").unwrap();
        let result = parse_module(
            r#"
Sub Main()
    Dim concrete As Counter, generic As Object, objects(0) As Counter
    Set concrete = New Counter
    ReplaceGeneric NewCount:=21, Target:=concrete
    Debug.Print concrete.Count
    Set generic = concrete
    ReplaceTyped NewCount:=42, Target:=generic
    Debug.Print generic.Count, concrete.Count, generic Is concrete
    Set objects(0) = concrete
    ReplaceGeneric Target:=objects(0), NewCount:=63
    Debug.Print objects(0).Count, concrete.Count
    On Error Resume Next
    ReplaceThenFail Target:=concrete
    Debug.Print Err.Number, concrete.Count
    Err.Clear
    ReplaceWithOtherClass Target:=concrete
    Debug.Print Err.Number, concrete.Count
    Err.Clear
    ClearGeneric Target:=concrete
    Debug.Print Err.Number, concrete Is Nothing
End Sub

Private Sub ReplaceGeneric(ByRef Target As Object, ByVal NewCount As Long)
    Set Target = New Counter
    Target.Count = NewCount
    Exit Sub
End Sub

Private Sub ReplaceTyped(ByRef Target As Counter, ByVal NewCount As Long)
    Set Target = New Counter
    Target.Count = NewCount
End Sub

Private Sub ReplaceThenFail(ByRef Target As Object)
    Set Target = New Counter
    Err.Raise 5
End Sub

Private Sub ReplaceWithOtherClass(ByRef Target As Object)
    Set Target = New Collection
End Sub

Private Sub ClearGeneric(ByRef Target As Object)
    Set Target = Nothing
End Sub
"#,
        )
        .unwrap()
        .load_with_classes(&[("Counter", class)])
        .unwrap()
        .invoke("Main", &[])
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "21",
                "42\t21\tFalse",
                "63\t21",
                "5\t21",
                "13\t21",
                "0\tTrue"
            ]
        );
    }

    #[test]
    fn class_fields_alias_byref_while_property_results_remain_values() {
        let module = parse_module(
            r#"
Sub Main()
    Dim instance As Counter
    Set instance = New Counter
    instance.Amount = 7
    Advance instance.Amount, instance.Amount
    Debug.Print instance.Amount
    Call Advance((instance.Amount), (instance.Amount))
    Debug.Print instance.Amount
    Advance instance.PropertyValue, instance.PropertyValue
    Debug.Print instance.PropertyValue
    With instance
        Call Advance(.Amount, .Amount)
    End With
    Debug.Print instance.Amount
    Advance instance.Amount, Release(instance)
    Debug.Print instance Is Nothing
End Sub

Private Function Release(ByRef instance As Counter) As Long
    Set instance = Nothing
    Release = 4
End Function

Private Sub Advance(ByRef leftValue As Long, ByRef rightValue As Long)
    leftValue = leftValue + 1
    Debug.Print rightValue
    rightValue = rightValue + 1
End Sub
"#,
        )
        .unwrap();
        let class = parse_module(
            r#"
Public Amount As Long
Private Hidden As Long
Public Property Get PropertyValue() As Long
    PropertyValue = 25
End Property
Private Sub Class_Terminate()
    Debug.Print Amount
End Sub
"#,
        )
        .unwrap();
        let output = module
            .load_with_classes(&[("Counter", class)])
            .unwrap()
            .invoke("Main", &[])
            .unwrap()
            .immediate_output;
        assert_eq!(
            output,
            [
                "8", "9", "9", "9", "25", "25", "10", "11", "4", "12", "True"
            ]
        );
    }

    #[test]
    fn dimensions_and_erases_an_array_held_by_a_byref_variant_element() {
        let module = parse_module(
            r#"
Option Explicit
Private outer As Variant

Sub Main()
    outer = Array(Array(5, 6), 44)
    ResizeInner outer(0)
    Debug.Print outer(0)(0), outer(0)(1), IsEmpty(outer(0)(3)), outer(1)
    EraseInner outer(0)
    Debug.Print IsEmpty(outer(0)), outer(1)
    ReDim outer(0 To 2)
    Debug.Print UBound(outer)
End Sub

Private Sub ResizeInner(ByRef inner As Variant)
    ReDim Preserve inner(0 To 3)
    Debug.Print UBound(inner)
    On Error Resume Next
    ReDim outer(0 To 3)
    Debug.Print Err.Number
    Err.Clear
    ReDim Preserve inner(1 To 2)
    Debug.Print Err.Number, LBound(inner), UBound(inner)
End Sub

Private Sub EraseInner(ByRef inner As Variant)
    Erase inner
    Debug.Print IsEmpty(inner)
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            [
                "3",
                "10",
                "9\t0\t3",
                "5\t6\tTrue\t44",
                "True",
                "True\t44",
                "2"
            ]
        );
    }

    #[test]
    fn writes_nested_value_and_object_elements_without_mutating_array_copies() {
        let module = parse_module(
            r#"
Sub Main()
    Dim root As Variant, snapshot As Variant, instance As Box
    root = Array(Array(Array(2, 3)), 41)
    snapshot = root
    root(0)(0)(1) = 9
    Debug.Print root(0)(0)(1), snapshot(0)(0)(1)
    On Error Resume Next
    root(0)(0)(5) = 14
    Debug.Print Err.Number, root(0)(0)(1)
    Err.Clear
    root(1)(0) = 14
    Debug.Print Err.Number, root(1)
    On Error GoTo 0
    Set instance = New Box
    instance.Data = Array(Array(5))
    Set instance.Data(0)(0) = New Box
    Debug.Print IsObject(instance.Data(0)(0))
    Set instance.Data(0)(0) = Nothing
    Debug.Print instance.Data(0)(0) Is Nothing
End Sub
"#,
        )
        .unwrap();
        let class = parse_module("Public Data As Variant").unwrap();
        let result = module
            .load_with_classes(&[("Box", class)])
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            ["9\t3", "9\t9", "13\t41", "True", "True"]
        );
    }

    #[test]
    fn collection_probe_runs_with_the_same_vba_as_excel() {
        let source = include_str!("../tests/fixtures/collection_parity.bas");
        let result = parse_module(source)
            .unwrap()
            .load()
            .unwrap()
            .invoke("CollectionParity", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "count\t3\tCollection",
                "entry\tfirst",
                "entry\t12",
                "entry\tlast",
                "lookup\t12\t12",
                "duplicate\t457",
                "invalid position\t5",
                "removed\t2\tlast",
            ]
        );
    }

    #[test]
    fn vba_collections_keep_order_keys_and_object_identity() {
        let module = parse_module(
            r#"
Option Explicit
Private items As New Collection

Sub Create()
    Dim wrapped As Box, anything As Object
    items.Add Item:="first", Key:="A"
    items.Add "third", Key:="C", After:="a"
    items.Add 2, Key:="B", Before:=2
    items.Add "invalid code unit", ChrW(&HD800&)
    Set wrapped = New Box
    wrapped.Number = 16
    items.Add wrapped, "D"
    Set anything = items("d")
    Debug.Print anything Is wrapped, anything.Number
    Debug.Print TypeName(items), TypeOf items Is VBA.Collection, CallByName(items, "Count", vbGet)
    Debug.Print items(1), (items)(2), items.Item(Index:="c"), items(ChrW(&HD800&))
    items.Remove "D"
    items.Remove Index:=4
    On Error Resume Next
    items.Add "duplicate", "a"
    Debug.Print Err.Number, items.Count
    Err.Clear
    items.Add "position", Before:=1, After:=1
    Debug.Print Err.Number, items.Count
    Err.Clear
    items.Remove "missing"
    Debug.Print Err.Number, items.Count
End Sub

Sub Read()
    Dim entry As Variant, separate As VBA.Collection
    Set separate = New VBA.Collection
    For Each entry In items
        separate.Add entry
    Next
    Debug.Print separate(1), separate(2), separate(3), separate Is items
    CallByName items, "Remove", vbMethod, 1
    Debug.Print items.Count, items(1), separate.Count
End Sub
"#,
        )
        .unwrap();
        let class = parse_module("Public Number As Long").unwrap();
        let mut session = module.load_with_classes(&[("Box", class)]).unwrap();
        assert_eq!(
            session.invoke("Create", &[]).unwrap().immediate_output,
            [
                "True\t16",
                "Collection\tTrue\t5",
                "first\t2\tthird\tinvalid code unit",
                "457\t3",
                "5\t3",
                "5\t3",
            ],
        );
        assert_eq!(
            session.invoke("Read", &[]).unwrap().immediate_output,
            ["first\t2\tthird\tFalse", "2\t2\t3"]
        );
    }

    #[test]
    fn dynamically_invokes_public_class_methods_and_properties() {
        let module = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim box As Box
    Dim other As Box
    Dim mode As VbCallType, modeQualified As VBA.VbCallType
    Set box = New Box
    Set other = New Box
    modeQualified = vbLet
    mode = modeQualified
    CallByName box, "Item", mode, 3, 20
    Debug.Print CallByName(box, "iTeM", vbGet, 3), CallByName(box, "Twice", vbMethod, 10)
    CallByName box, "Peer", vbSet, other
    Debug.Print CallByName(box, "Peer", vbGet) Is other
    CallByName box, "Peer", vbSet, Nothing
    Debug.Print CallByName(box, "Peer", vbGet) Is Nothing
    Debug.Print VBA.CallByName(ProcName:="Total", CallType:=vbGet, Object:=box)
    On Error Resume Next
    CallByName box, "PrivateMember", vbMethod
    Debug.Print Err.Number
    CallByName box, "Twice", vbGet, 1
    Debug.Print Err.Number
    CallByName box, "Item", 9
    Debug.Print Err.Number
    CallByName box, "Peer", vbSet, 1
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let class = parse_module(
            r#"
Public Total As Long
Private related As Box
Public Property Let Item(ByVal index As Long, ByVal amount As Long)
    Total = amount + index
End Property
Public Property Get Item(ByVal index As Long) As Long
    Item = Total - index
End Property
Public Function Twice(ByVal input As Long) As Long
    Twice = input * 2
End Function
Public Property Set Peer(ByVal input As Box)
    Set related = input
End Property
Public Property Get Peer() As Box
    Set Peer = related
End Property
Private Sub PrivateMember()
    Err.Raise 17
End Sub
"#,
        )
        .unwrap();
        let result = module
            .load_with_classes(&[("Box", class)])
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            ["20\t20", "True", "True", "23", "438", "438", "5", "424"]
        );
    }

    #[test]
    fn string_comparison_preserves_isolated_code_units_and_odd_bytes() {
        let result = parse_module(
            r#"
Option Compare Text
Sub Check()
    Dim x As String, y As String, a As String, b As String
    x = ChrW(&HD800)
    y = ChrW(&HD801)
    a = "a" & x
    b = "A" & x
    Debug.Print StrComp(x, y, vbBinaryCompare), StrComp(y, x, vbTextCompare)
    Debug.Print StrComp(a, b, vbBinaryCompare), StrComp(a, b), a = b
    Debug.Print x = ChrW(&HFFFD), x < y
    Debug.Print StrComp(ChrB(65), ChrB(66), vbBinaryCompare), StrComp(ChrB(65), "")
    Debug.Print StrComp(ChrB(65), ChrB(65), vbTextCompare)
    Debug.Print x Like y, x Like x, x Like ("[" & x & "]"), x Like "?"
    Debug.Print ("A" & x) Like ("a*" & x), ChrB(65) Like ChrB(66), ChrB(65) Like "?"
    Debug.Print InStr(1, a, b, vbTextCompare), InStr(1, a, y, vbTextCompare)
    Debug.Print InStrRev(a & b, a, Compare:=vbTextCompare)
    Debug.Print InStrB(1, a, x, vbTextCompare), InStrB(2, a, "", vbTextCompare)
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Check", &[])
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "-1\t1",
                "1\t0\tTrue",
                "False\tTrue",
                "-1\t1",
                "0",
                "False\tTrue\tTrue\tTrue",
                "True\tFalse\tTrue",
                "1\t0",
                "3",
                "3\t2",
            ]
        );
    }

    #[test]
    fn procedure_type_suffixes_validate_the_selected_binding() {
        let mut main = parse_module(
            r#"
Sub Run()
    Debug.Print Result&(), Tools.Result$(), Result
    On Error Resume Next
    Debug.Print Result$()
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Result$
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Tools.Result&()
    Debug.Print Err.Number
End Sub
Private Function Result() As Long
    Result = 20
End Function
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        let tools =
            parse_module("Public Function Result() As String\n Result = \"peer\"\nEnd Function")
                .unwrap()
                .load()
                .unwrap();
        let mut project = [("Tools".into(), tools)].into();
        let result = main
            .invoke_with_project("Run", &[], &mut project, &mut crate::host::NoHost)
            .unwrap();
        assert_eq!(result.immediate_output, ["20\tpeer\t20", "13", "13", "13"]);
    }

    #[test]
    fn left_with_two_arguments_skips_parameterless_scalar_procedures() {
        let mut main = parse_module(
            r#"
Sub Run()
    Debug.Print Left, Left(), Left("abc", 2), VBA.Left("xyz", 2)
    Debug.Print Lower.Check()
End Sub
Private Function Left() As String
    Left = "local"
End Function
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        let lower = parse_module(
            r#"
Public Function Check() As String
    Check = Left("rust", 3)
End Function
Public Property Get Left() As Long
    Left = 9
End Property
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        let mut project = [("Lower".into(), lower)].into();
        let result = main
            .invoke_with_project("Run", &[], &mut project, &mut crate::host::NoHost)
            .unwrap();
        assert_eq!(result.immediate_output, ["local\tlocal\tab\txy", "rus"]);

        let imported = parse_module(
            "Public Function Left(ByVal text As String, ByVal length As Long) As String\nLeft = text & length\nEnd Function",
        )
        .unwrap()
        .load()
        .unwrap();
        project.insert("Imported".into(), imported);
        let result = main
            .invoke_with_project("Run", &[], &mut project, &mut crate::host::NoHost)
            .unwrap();
        assert_eq!(result.immediate_output, ["local\tlocal\tabc2\txy", "rust3"]);
    }

    #[test]
    fn module_fields_cannot_share_a_procedure_name() {
        for (source, declaration_name) in [
            ("Public Label As Long\nSub LABEL()\nEnd Sub", "LABEL"),
            (
                "Private Label As String\nProperty Get Label() As String\nEnd Property",
                "Label",
            ),
            ("Const Label = 1\nFunction Label%()\nEnd Function", "Label%"),
        ] {
            let diagnostic = parse_module(source).unwrap_err();
            assert_eq!(diagnostic.message, "Ambiguous name detected: label");
            assert_eq!(
                &source[diagnostic.range.start..diagnostic.range.end],
                declaration_name
            );
        }
        let result = parse_module(
            r#"
Private stored As Long
Sub Run()
    Dim count As Long
    count = 8
    Debug.Print count, ReadCount()
End Sub
Function Count() As Long
    Count = 2
End Function
Function ReadCount() As Long
    Value = Count()
    ReadCount = Value
End Function
Property Get Value() As Long
    Value = stored
End Property
Property Let Value(ByVal number As Long)
    stored = number
End Property
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(result.immediate_output, ["8\t2"]);
    }

    #[test]
    fn bare_project_names_take_precedence_over_the_vba_library() {
        let mut main = parse_module(
            r#"
Sub Run()
    Debug.Print Rnd, Rnd(), Now, Now(), vbSunday, vbTuesday, VBA.vbTuesday
    Debug.Print VarType(VBA.Rnd), IsDate(VBA.Now)
End Sub
Private Function Rnd() As Long
    Rnd = 42
End Function
Private Function vbSunday() As Long
    vbSunday = 77
End Function
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        let other = parse_module(
            r#"
Public Enum Labels
    vbTuesday = 90
End Enum
Public Function Now() As Long
    Now = 73
End Function
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        let mut project = [("Other".into(), other)].into();
        let result = main
            .invoke_with_project("Run", &[], &mut project, &mut crate::host::NoHost)
            .unwrap();
        assert_eq!(
            result.immediate_output,
            ["42\t42\t73\t73\t77\t90\t3", "4\tTrue"]
        );
    }

    #[test]
    fn project_module_qualifiers_follow_enclosing_module_precedence() {
        let mut main = parse_module(
            r#"
Sub Run()
    Debug.Print Store.Count, Store.Item(1) + 1
    Debug.Print Tools.ReadModule(), Tools.ReadLocal(), Tools.Data()
End Sub
Sub TryUnqualified()
    Debug.Print Data()
End Sub
Private Function Store() As Collection
    Set Store = New Collection
    Store.Add CInt(32767)
End Function
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        let store = parse_module("Public Count As Long\n")
            .unwrap()
            .load()
            .unwrap();
        let data = parse_module("Public Value As Long\n")
            .unwrap()
            .load()
            .unwrap();
        let tools = parse_module(
            r#"
Public Function Data() As Long
    Data = 42
End Function
Public Function ReadLocal() As Long
    ReadLocal = Data()
End Function
Public Function ReadModule() As Long
    ReadModule = Store.Count
End Function
"#,
        )
        .unwrap()
        .load()
        .unwrap();
        let mut project = [
            ("Store".into(), store),
            ("Data".into(), data),
            ("Tools".into(), tools),
        ]
        .into();
        let result = main
            .invoke_with_project("Run", &[], &mut project, &mut crate::host::NoHost)
            .unwrap();
        assert_eq!(result.immediate_output, ["1\t32768", "0\t42\t42"]);
        let error = main
            .invoke_with_project(
                "TryUnqualified",
                &[],
                &mut project,
                &mut crate::host::NoHost,
            )
            .unwrap_err();
        assert_eq!(error.number, 35);
    }

    #[test]
    fn indexes_public_object_fields_through_standard_modules_and_classes() {
        let class = parse_module(
            r#"
Private entries(0 To 2) As Variant
Public Property Get Item(Optional ByVal Index As Long = 0) As Variant
Attribute Item.VB_UserMemId = 0
    If IsObject(entries(Index)) Then
        Set Item = entries(Index)
    Else
        Item = entries(Index)
    End If
End Property
Public Property Let Item(Optional ByVal Index As Long = 0, ByVal newValue As Variant)
    entries(Index) = newValue
End Property
Public Property Set Item(Optional ByVal Index As Long = 0, ByVal newValue As Variant)
    Set entries(Index) = newValue
End Property
"#,
        )
        .unwrap();
        let holder = parse_module(
            r#"
Public Box As New BoxClass
Public Objects(0 To 2) As BoxClass
Private HiddenBox As New BoxClass
"#,
        )
        .unwrap();
        let classes = [("BoxClass", class), ("Holder", holder)];
        let storage = parse_module(
            r#"
Public Box As New BoxClass
Public Items As New Collection
Public UnsetBox As BoxClass
Public Numbers(0 To 2) As Long
Private PrivateBox As New BoxClass
"#,
        )
        .unwrap()
        .load_with_classes(&classes)
        .unwrap();
        let mut main = parse_module(
            r#"
Option Explicit
Sub Run()
    Dim child As New BoxClass, alias As BoxClass
    Storage.Box(Index:=2) = 21
    Storage.Box = 8
    Debug.Print Storage.Box(Index:=2), Storage.Box
    Set Storage.Box(1) = child
    Set alias = Storage.Box(1)
    Debug.Print alias Is child
    Storage.Items.Add "kept", "key"
    Debug.Print Storage.Items(1), Storage.Items("key")
    Storage.Numbers(1) = 10
    Bump Storage.Numbers(1)
    Debug.Print Storage.Numbers(1)
    On Error Resume Next
    Debug.Print Storage.UnsetBox(1)
    Debug.Print Err.Number
End Sub
Sub PrivateDenied()
    Debug.Print Storage.PrivateBox(1)
End Sub
Sub ClassFields()
    Dim owner As New Holder, child As New BoxClass, alias As BoxClass
    With owner
        .Box(Index:=2) = 21
        .Box = 8
        Debug.Print .Box(2), .Box
        Set .Box(1) = child
        Set alias = .Box(1)
        Debug.Print alias Is child
        Set .Objects(2) = alias
        Set alias = .Box
        Set .Box = child
        Debug.Print .Box Is .Objects(2), alias(2)
        On Error Resume Next
        Debug.Print .HiddenBox(1)
        Debug.Print Err.Number
    End With
End Sub
Sub Bump(ByRef number As Long)
    number = number + 1
End Sub
"#,
        )
        .unwrap()
        .load_with_classes(&classes)
        .unwrap();
        let mut project = [("Storage".into(), storage)].into();
        let output = main
            .invoke_with_project("Run", &[], &mut project, &mut crate::host::NoHost)
            .unwrap();
        assert_eq!(
            output.immediate_output,
            ["21\t8", "True", "kept\tkept", "11", "91"]
        );
        assert_eq!(
            main.invoke_with_project("PrivateDenied", &[], &mut project, &mut crate::host::NoHost)
                .unwrap_err()
                .number,
            35
        );
        assert_eq!(
            main.invoke("ClassFields", &[]).unwrap().immediate_output,
            ["21\t8", "True", "True\t21", "438"]
        );
    }

    #[test]
    fn invokes_class_defaults_from_exported_member_attributes() {
        let program = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim box As New DefaultBox, child As New DefaultBox, ref As DefaultBox
    Dim ordinary As New Ordinary
    box(2) = 32767
    Debug.Print box(2), VarType(box(2) + 1)
    Let box = 15
    Debug.Print box, box()
    Set box(3) = child
    Set ref = box(3)
    Debug.Print ref Is child
    child(0) = 77
    Debug.Print box(3)
    On Error Resume Next
    Debug.Print ordinary(1)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let class = parse_module(
            r#"
Attribute VB_Name = "DefaultBox"
Option Explicit
Private entries(0 To 5) As Variant
Public Property Get Entry(Optional ByVal Index As Long = 0) As Variant
Attribute Entry.VB_Description = "An indexed entry"
Attribute Entry.VB_UserMemId = 0
    If IsObject(entries(Index)) Then
        Set Entry = entries(Index)
    Else
        Entry = entries(Index)
    End If
End Property
Public Property Let Entry(Optional ByVal Index As Long = 0, ByVal amount As Variant)
    entries(Index) = amount
End Property
Public Property Set Entry(Optional ByVal Index As Long = 0, ByVal ref As Variant)
    Set entries(Index) = ref
End Property
"#,
        )
        .unwrap();
        let ordinary = parse_module(
            "Public Function Item(ByVal index As Long) As Long\nItem = index\nEnd Function\n",
        )
        .unwrap();
        let result = program
            .load_with_classes(&[("DefaultBox", class), ("Ordinary", ordinary)])
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            ["32767\t3", "15\t15", "True", "77", "438"]
        );
        let duplicate = r#"
Public Function First() As Long
Attribute First.VB_UserMemId = 0
End Function
Public Function Second() As Long
Attribute Second.VB_UserMemId = 0
End Function
"#;
        assert!(
            parse_module(duplicate)
                .unwrap_err()
                .message
                .contains("only one default")
        );
    }

    #[test]
    fn bang_access_passes_case_preserving_names_to_default_members() {
        let module = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim probe As KeyProbe
    Dim normal!
    normal! = 1.25
    Set probe = New KeyProbe
    Debug.Print probe!KeyCase, probe![First key], probe!Typed$, normal!
    probe!Slot = "Stored"
    With probe
        Debug.Print !Slot, ![Second key]
        ![With key] = "From With"
        Debug.Print ![With key]
    End With
    Debug.Print probe _
        ! _
        ContinuedKey
End Sub
"#,
        )
        .unwrap();
        let class = parse_module(
            r#"
Private lastKey As String
Private lastValue As String
Public Property Get Entry(ByVal key As String) As String
Attribute Entry.VB_UserMemId = 0
    If key = lastKey Then Entry = lastValue Else Entry = key
End Property
Public Property Let Entry(ByVal key As String, ByVal assigned As String)
    lastKey = key
    lastValue = assigned
End Property
"#,
        )
        .unwrap();
        let result = module
            .load_with_classes(&[("KeyProbe", class)])
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "KeyCase\tFirst key\tTyped\t1.25",
                "Stored\tSecond key",
                "From With",
                "ContinuedKey"
            ]
        );
        assert!(parse_module("Sub Main()\nDebug.Print probe !Key\nEnd Sub").is_err());
        assert!(parse_module("Sub Main()\nDebug.Print !Key\nEnd Sub").is_err());
    }

    #[test]
    fn scalar_default_getters_preserve_their_declared_type_through_class_chains() {
        let source = parse_module(
            r#"
Sub Run()
    Dim typed As New FixedBox, chain As New OuterBox, late As Object
    Dim text As Variant
    Set late = typed
    text = "32767"
    Debug.Print VarType(chain + 1), chain + 1, late + 1
    Debug.Print typed = text, late = text, chain = text
    Select Case late
        Case text: Debug.Print "wrong case"
        Case 32767: Debug.Print "numeric case"
    End Select
    On Error Resume Next
    Debug.Print typed + 1
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let fixed_box = parse_module(
            "Public Property Get Entry() As Integer\nAttribute Entry.VB_UserMemId = 0\nEntry = 32767\nEnd Property",
        )
        .unwrap();
        let outer_box = parse_module(
            "Public Property Get Entry() As VariantBox\nAttribute Entry.VB_UserMemId = 0\nSet Entry = New VariantBox\nEnd Property",
        )
        .unwrap();
        let variant_box = parse_module(
            "Public Property Get Entry(Optional index As Long = 32767) As Variant\nAttribute Entry.VB_UserMemId = 0\nEntry = CInt(index)\nEnd Property",
        )
        .unwrap();
        let output = source
            .load_with_classes(&[
                ("FixedBox", fixed_box),
                ("OuterBox", outer_box),
                ("VariantBox", variant_box),
            ])
            .unwrap()
            .invoke("Run", &[])
            .unwrap();
        assert_eq!(
            output.immediate_output,
            ["3\t32768\t32768", "True\tFalse\tFalse", "numeric case", "6"]
        );
    }

    #[test]
    fn vartype_reads_an_interpreted_default_property_once() {
        let module = parse_module(
            r#"
Sub Main()
    Dim box As New TYPEDBOX, indexed As New IndexedBox, ordinary As New OrdinaryBox
    Dim missing As TypedBox, values As New Collection
    Debug.Print VarType(box), box.Reads, TypeName(box), TypeOf box Is typedbox
    Debug.Print VarType(box), box.Reads
    Debug.Print VarType(indexed), VarType(ordinary), VarType(missing), VarType(values)
    On Error Resume Next
    Debug.Print VarType(box)
    Debug.Print Err.Number, box.Reads
End Sub
"#,
        )
        .unwrap();
        let typed = parse_module(
            r#"
Public Reads As Long
Public Property Get Current(Optional ByVal Index As Long = 42) As Variant
Attribute Current.VB_UserMemId = 0
    Reads = Reads + 1
    Select Case Reads
        Case 1: Current = Index
        Case 2: Current = "text"
        Case Else: Err.Raise 7
    End Select
End Property
"#,
        )
        .unwrap();
        let indexed = parse_module(
            r#"
Public Property Get Item(ByVal Index As Long) As Long
Attribute Item.VB_UserMemId = 0
    Item = Index
End Property
"#,
        )
        .unwrap();
        let ordinary =
            parse_module("Public Property Get Value() As Long\n    Value = 42\nEnd Property\n")
                .unwrap();
        let result = module
            .load_with_classes(&[
                ("TypedBox", typed),
                ("IndexedBox", indexed),
                ("OrdinaryBox", ordinary),
            ])
            .unwrap()
            .invoke("Main", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            ["3\t1\tTypedBox\tTrue", "8\t2", "9\t9\t9\t9", "7\t3"]
        );
    }

    #[test]
    fn rounds_doubles_and_exact_fixed_point_values_to_even() {
        let module = parse_module(
            r#"
Sub Main()
    Debug.Print Round(0.12335, 4) = 0.1234, Round(0.12345, 4) = 0.1234
    Debug.Print Round(0.12355, 4) = 0.1236, Round(0.12365, 4) = 0.1236
    Debug.Print Round(0.00005, 4), Round(-2.5), Round(-3.5)
    Debug.Print VBA.Round(NumDigitsAfterDecimal:=2, Number:=1.225@) = 1.22@
    Debug.Print Round(CDec("2.675"), 2) = CDec("2.68"), Round(1E+300, 22) = 1E+300
    Debug.Print Round(1E-300, 2), Round(1E-20, 20) = 1E-20, IsNull(Round(Null))
    On Error Resume Next
    Debug.Print Round(1#, -1)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Round(1#, 23)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Round(922337203685477.5807@)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "True\tTrue",
                "True\tTrue",
                "0\t-2\t-4",
                "True",
                "True\tTrue",
                "0\tTrue\tTrue",
                "5",
                "5",
                "6",
            ]
        );
    }

    #[test]
    fn partitions_numeric_intervals_with_fixed_width_labels() {
        let module = parse_module(
            r#"
Sub Main()
    Debug.Print "[" & Partition(-1, 0, 99, 5) & "]"
    Debug.Print "[" & VBA.Partition(Interval:=5, Stop:=99, Number:=4.5, Start:=0) & "]"
    Debug.Print "[" & Partition(5.5, 0, 99, 5) & "]"
    Debug.Print "[" & Partition(1010, 100, 1010, 20) & "]"
    Debug.Print "[" & Partition(100, 0, 99, 5) & "]"
    Debug.Print "[" & Partition(100, 0, 1, 1) & "]"
    Debug.Print "[" & Partition(2147483647, 0, 2147483647, 2147483646) & "]"
    Debug.Print IsNull(Partition(100, 0, Null, 1))
    On Error Resume Next
    Debug.Print Partition(0, 0, 10, 0)
    Debug.Print Err.Number
    Debug.Print Partition(0, 10, 10, 1)
    Debug.Print Err.Number
    Debug.Print Partition(2147483648#, 0, 10, 1)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            [
                "[   : -1]",
                "[  0:  4]",
                "[  5:  9]",
                "[1000:1010]",
                "[100:   ]",
                "[100:100]",
                "[2147483646:2147483647]",
                "True",
                "5",
                "5",
                "6",
            ]
        );
    }

    #[test]
    fn uses_vba_library_constants_in_declarations_and_qualified_expressions() {
        let module = parse_module(
            r#"
Option Explicit
Private Const defaultType As VBA.VbVarType = VBA.vbLong
Private Const comparison As VbCompareMethod = vbTextCompare
Sub Main()
    Dim vbLong As Integer
    vbLong = 9
    Debug.Print defaultType, comparison, vbLong, VBA.vbLong
    Debug.Print Len(VBA.vbCrLf), VBA.vbCalHijri
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["3\t1\t9\t3", "2\t1"]
        );
    }

    #[test]
    fn rejects_module_properties_and_declarations_that_reuse_enum_member_names() {
        let enumeration = "Private Enum Status\n    Ready = 1\nEnd Enum\n";
        for declaration in [
            "Private Ready As Long\n",
            "Private Const READY = 2\n",
            "Private Property Get Ready&()\nEnd Property\n",
            "Private Property Let Ready(ByVal value As Long)\nEnd Property\n",
            "Private Property Set Ready(ByVal value As Object)\nEnd Property\n",
        ] {
            let source = format!("{enumeration}{declaration}");
            let Err(error) = parse_module(&source) else {
                panic!("Expected a duplicate name diagnostic for {declaration}");
            };
            assert_eq!(error.message, "Ambiguous name detected: ready");
            assert_eq!(error.range.line, 4);
            assert!(
                source[error.range.start..error.range.end]
                    .to_ascii_lowercase()
                    .starts_with("ready")
            );
        }
        let source = format!("Private Ready As Long\n{enumeration}");
        let Err(error) = parse_module(&source) else {
            panic!("An Enum declared later still conflicts with module variables");
        };
        assert_eq!(error.range.line, 1);

        let module = parse_module(&format!(
            "{enumeration}\nPrivate Property Get Status() As Long\n  Status = Ready\nEnd Property\n\nSub Main()\n  Debug.Print Status\nEnd Sub"
        )).unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["1"]
        );
    }

    #[test]
    fn resolves_msgbox_constants_through_their_own_builtin_enum() {
        let module = parse_module(
            r#"
Option Explicit
Private Const Choice As Long = VBA.VbMsgBoxStyle.vbYesNo
Private Const Answer As Long = VbMsgBoxResult.vbYes

Sub Main()
    Debug.Print Choice, Answer, VBA.VbMsgBoxResult.vbNo, VbMsgBoxStyle.vbDefaultButton2
    Debug.Print TypeName(VBA.VbMsgBoxStyle.vbOKOnly), TypeName(VbMsgBoxResult.vbCancel)
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["4\t6\t7\t256", "Long\tLong"]
        );

        let shadowed = parse_module(
            r#"
Option Explicit
Private Enum VbMsgBoxStyle
    vbYesNo = 123
End Enum
Private Const LocalStyle As Long = VbMsgBoxStyle.vbYesNo
Private Const BuiltinStyle As Long = VBA.VbMsgBoxStyle.vbYesNo

Sub Main()
    Debug.Print LocalStyle, BuiltinStyle, VbMsgBoxStyle.vbYesNo, VBA.VbMsgBoxStyle.vbYesNo
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            shadowed
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["123\t4\t123\t4"]
        );
        assert!(parse_module("Const Invalid = VBA.VbMsgBoxStyle.vbYes\n").is_err());
        assert!(parse_module("Private Enum VbMsgBoxStyle\nCustom = 1\nEnd Enum\nConst Invalid = VbMsgBoxStyle.vbYesNo\n").is_err());
    }

    #[test]
    fn binds_unqualified_builtin_library_enum_types_as_long() {
        let module = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim calc As XlCalculation, border As fmBorderStyle
    Dim activeCalendar As VbCalendar, legacyType As VBA.VbVarType
    calc = -4135
    border = 1
    activeCalendar = vbCalHijri
    legacyType = vbLong
    Debug.Print VarType(calc), VarType(border), VarType(activeCalendar), VarType(legacyType)
    Debug.Print calc, border, activeCalendar, legacyType
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["3\t3\t3\t3", "-4135\t1\t1\t3"]
        );
    }

    #[test]
    fn writes_typed_class_and_standard_module_properties() {
        let class = parse_module(
            r#"
Private last As String
Public Sub SetLocal()
    Text$(slot:=1) = "local"
End Sub
Public Property Get Text$(ByVal slot As Long)
    Text$ = last & CStr(slot)
End Property
Public Property Let Text(ByVal slot As Long, ByVal value As String)
    last = value & CStr(slot)
End Property
"#,
        )
        .unwrap();
        let support = parse_module(
            r#"
Private score As Long
Private stored As Object
Public Property Get Points&(ByVal pos As Long)
    Points& = score + pos
End Property
Public Property Let Points(ByVal pos As Long, ByVal value As Long)
    score = pos + value
End Property
Public Property Get Retained() As Object
    Set Retained = stored
End Property
Public Property Set Retained(ByVal value As Object)
    Set stored = value
End Property
"#,
        )
        .unwrap();
        let caller = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim card As New CardType
    card.Text$(slot:=2) = "note"
    Support.Points&(pos:=3) = 10
    Set Support.Retained = card
    Debug.Print card.Text$(4), Support.Points&(5), Support.Retained Is card
    Set Retained = Nothing
    Debug.Print Support.Retained Is Nothing
    Points&(pos:=7) = 20
    Debug.Print Support.Points&(4)
    Call card.SetLocal()
    Debug.Print card.Text$(3)
    On Error Resume Next
    card.Text&(1) = 0
    Debug.Print Err.Number, card.Text$(6)
End Sub
"#,
        )
        .unwrap();
        let mut session = caller.load_with_classes(&[("CardType", class)]).unwrap();
        let mut modules = [("Support".into(), support.load().unwrap())].into();
        assert_eq!(
            session
                .invoke_with_project("Main", &[], &mut modules, &mut crate::host::NoHost)
                .unwrap()
                .immediate_output,
            ["note24\t18\tTrue", "True", "31", "local13", "13\tlocal16"]
        );
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn calls_and_indexes_longlong_identifiers_with_caret_suffixes() {
        let module = parse_module(
            r#"
Option Explicit
Function Adjust^(ByVal value As LongLong)
    Adjust^ = value + 1
End Function
Sub Main()
    Dim data^(0)
    data^(0) = Adjust^(CLngLng(4294967296#))
    Debug.Print VarType(data^(0)), data^(0)
    Debug.Print 3 ^ (2), 2^3
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["20\t4294967297", "9\t8"]
        );
    }

    #[test]
    fn constant_bounds_and_defaults_can_call_vba_intrinsics() {
        let module = parse_module(
            r#"
Option Compare Text
Const Matches = "scope" = "SCOPE"
Private Enum Counts
    Entries = Len("abc")
End Enum
Private Function AddOne(Optional ByVal base As Long = CLng(CSng(2.5))) As Long
    AddOne = base + 1
End Function
Sub Run()
    Dim items(1 To Len("xyz")) As Long
    Debug.Print Matches, Counts.Entries, UBound(items), AddOne()
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Run", &[]).unwrap();
        assert_eq!(result.immediate_output, ["True\t3\t3\t3"]);
        let binary = parse_module(
            "Const Matches = \"scope\" = \"SCOPE\"\nSub Run()\nDebug.Print Matches\nEnd Sub",
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Run", &[])
        .unwrap();
        assert_eq!(binary.immediate_output, ["False"]);

        let fault = parse_module("Sub F(Optional value As Long = CLng(CSng(1E40)))\nEnd Sub")
            .err()
            .unwrap();
        assert!(fault.message.contains("Overflow"));
        assert!(parse_module("Const Invalid = CLng(1)\nSub Run()\nEnd Sub").is_err());
    }

    #[test]
    fn builtin_variant_results_promote_consistently_in_conditional_and_runtime_expressions() {
        let module = parse_module(
            r#"
#If Abs(CInt(-32767)) + 1 = 32768 And Sgn(1) + 32767 = 32768 Then
Sub Run(Optional ByVal bound As Double = Len("x") + 2147483647)
    Debug.Print VarType(VBA.Abs(CInt(-32767)) + 1), VarType(Sgn(1) + 32767)
    Debug.Print bound = 2147483648#, LenB("x") + 2147483647 = 2147483649#
End Sub
#Else
Sub Run()
    Err.Raise 5
End Sub
#End If
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Run", &[])
                .unwrap()
                .immediate_output,
            ["3\t3", "True\tTrue"]
        );
    }

    #[test]
    fn runtime_boolean_conditions_use_the_workbook_regional_settings() {
        struct French;
        impl crate::Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let output = parse_module(
            r#"
Sub Main()
    Dim flag As String, calls As Long
    If "0,0" Then
        Debug.Print "wrong"
    ElseIf "1,5" Then
        Debug.Print "branch"
    End If
    flag = "0,0"
    Do Until flag
        calls = calls + 1
        flag = "-0,25"
    Loop
    Debug.Print calls, IIf("-0,25", "yes", "no"), IIf("0,0", "yes", "no")
    Debug.Print Switch("0,0", "no", "1,5", "yes"), IsNull(Switch(Null, "no"))
    On Error Resume Next
    Debug.Print Switch("1,5", "yes", "invalide", "no")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Main", &[], &mut French)
        .unwrap();
        assert_eq!(
            output.immediate_output,
            ["branch", "1\tyes\tno", "yes\tTrue", "13"]
        );
    }

    #[test]
    fn localized_numeric_intrinsics_keep_the_original_numeric_subtypes() {
        struct French;
        impl crate::Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }

        let result = parse_module(
            r#"
Sub Run()
    Debug.Print Abs("-2,5"), Int("-2,5"), Fix("-2,5"), Sgn("-2,5")
    Debug.Print VarType(Abs("-2,5")), VarType(Abs(CCur("-2,5"))), VarType(Fix(CSng("-2,5")))
    Debug.Print IsNull(Abs(Null)), IsNull(Int(Null)), IsNull(Fix(Null)), IsNull(Sgn(Null))
    Debug.Print Len(CDate("29 février 2024")), LenB(CDate("29 février 2024"))
    On Error Resume Next
    Debug.Print Int("invalid")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut French)
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "2.5\t-3\t-2\t-1",
                "5\t6\t4",
                "True\tTrue\tTrue\tTrue",
                "10\t20",
                "13"
            ]
        );
    }

    #[test]
    fn arithmetic_operators_parse_regional_currency_text_without_rounding_to_currency() {
        struct French;
        impl Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let output = parse_module(
            r#"
Sub Run()
    Dim d As Date, amount As Currency, exact As Variant
    d = CDate(-1.75)
    amount = CCur("2,5")
    exact = CDec("9007199254740993,00001")
    Debug.Print CDbl(d + "€0,25"), VarType(d + "€0,25"), CDbl(d - "(0,25 €)")
    Debug.Print CDbl("€0,25001" + d) = CDbl(d + CDbl("0,25001"))
    Debug.Print amount * "€0,125", VarType(amount * "€0,125")
    Debug.Print amount / "€0,125", VarType(amount / "€0,125")
    Debug.Print exact + "0,00001 €" = CDec("9007199254740993,00002"), VarType(exact + "0,00001 €")
    Debug.Print "€0,25" + "€0,25", IsNull(d + Null)
    On Error Resume Next
    Debug.Print amount * "0,125 £"
    Debug.Print Err.Number
    Err.Clear
    Debug.Print amount / "€0,0"
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut French)
        .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "-1.5\t7\t-1.5",
                "True",
                "0.3125\t5",
                "20\t5",
                "True\t14",
                "€0,25€0,25\tTrue",
                "13",
                "11",
            ]
        );
    }

    #[test]
    fn numeric_coercion_accepts_both_amount_and_number_strings() {
        struct French;
        impl Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let output = parse_module(
            r#"
Sub Run()
    Dim count As Long, quote As Single
    count = "€1 234,5"
    quote = "(1,25 €)"
    Debug.Print count, quote, CDbl("€0,25001") = CDbl("0,25001")
    Debug.Print CByte("255,49 €"), CInt("(2,5 €)"), CLng("€12,35 D+1")
    Debug.Print CBool("€0"), CBool("0,01 €"), IsNumeric("1,25 €"), IsNumeric("1,25 £")
    Debug.Print CDec("9 007 199 254 740 993,00001 €") = CDec("9 007 199 254 740 993,00001")
    Debug.Print CCur("0,00025 €"), CSng("€1,25") = "€1,25"
    Debug.Print -"€1,25", Not "€1,5", 5 Mod "€2,5"
    On Error Resume Next
    Debug.Print CByte("€255,5")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CLng("€1E400")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CDec("0,1 £")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut French)
        .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "1234\t-1.25\tTrue",
                "255\t-2\t124",
                "False\tTrue\tTrue\tFalse",
                "True",
                "0.0002\tTrue",
                "-1.25\t-3\t1",
                "6",
                "6",
                "13",
            ]
        );
    }

    #[test]
    fn bitwise_operators_coerce_regional_text_with_fixed_point_and_date_operands() {
        struct French;
        impl Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let output = parse_module(
            r#"
Sub Run()
    Debug.Print CCur("6,5") And "3,0", CDate(-1.25) Xor "2,0"
    Debug.Print CDec("2147483647,499999") Or "0,0", "3,5" Eqv CCur("6,5")
    Debug.Print "0,0" Imp CDec("1,5"), Null And "0,0"
    On Error Resume Next
    Debug.Print CDec("2147483647,5") Or "0,0"
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CDate(-1.25) Xor "invalide"
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut French)
        .unwrap();
        assert_eq!(
            output.immediate_output,
            ["2\t-3", "2147483647\t-3", "-1\t0", "6", "13"]
        );
    }

    #[test]
    fn unary_numeric_operators_preserve_fixed_point_precision_and_locale() {
        struct French;
        impl crate::Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let result = parse_module(
            r#"
Sub Run()
    Debug.Print -"1,5", Not "2,5", VarType(Not Empty)
    Debug.Print Not CDec("2147483647,4999999"), Not CDec("-2147483648,5")
    Debug.Print Not CCur("2,5"), Not CCur("-3,5"), VarType(Not CCur(0))
    Debug.Print IsNull(Not Null), IsNull(-Null)
    On Error Resume Next
    Debug.Print Not CDec("2147483647,5")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print -"invalid"
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut French)
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "-1.5\t-3\t2",
                "-2147483648\t2147483647",
                "-3\t3\t3",
                "True\tTrue",
                "6",
                "13",
            ]
        );
    }

    #[test]
    fn double_to_text_rounds_normal_notation_at_vba_precision() {
        struct French;
        impl Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let result = parse_module(
            r#"
Sub Run()
    Dim precise As Double, text As String
    precise = 1.2345678901234567#
    text = precise
    Debug.Print CStr(precise), text, "value=" & precise
    Debug.Print precise Like "1,23456789012346", CStr(-12.50000000000001#)
    Debug.Print CStr(123456789012344.5#), CStr(-123456789012345.5#)
    Debug.Print CStr(999999999999999.5#), CStr(1000000000000000#)
    Debug.Print CStr(CCur("123456789012345,1234")), CStr(CDec("123456789012345,123456789"))
    Debug.Print CStr(0.25#), CStr(CSng(1.25)), CStr(-0#)
    Debug.Print Str(precise), Str$(Number:="-1,25E20"), Str$(-0#)
    Debug.Print Str(CCur("123456789012345,1234")), Str$(CDec("123456789012345,123456789"))
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut French)
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "1,23456789012346\t1,23456789012346\tvalue=1,23456789012346",
                "True\t-12,5",
                "123456789012344\t-123456789012346",
                "1E+15\t1E+15",
                "123456789012345,1234\t123456789012345,123456789",
                "0,25\t1,25\t0",
                " 1.23456789012346\t-1.25E+20\t 0",
                " 123456789012345.1234\t 123456789012345.123456789",
            ]
        );
    }

    #[test]
    fn string_comparison_and_search_coerce_numeric_and_date_inputs_regionally() {
        struct French;
        impl Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let result = parse_module(r#"
Option Compare Text
Sub Run()
    Dim exact As Variant
    exact = CDec("9007199254740993,0001")
    Debug.Print StrComp(1.25, "1,25", vbBinaryCompare), StrComp(#2/29/2024#, "29/02/2024")
    Debug.Print StrComp("9007199254740993,0001", exact, vbTextCompare)
    Debug.Print InStr(1, 1.25, ",", vbBinaryCompare), InStr(1, 1.25, ",", vbTextCompare), InStr(1.25, ",")
    Debug.Print InStrB(1, 1.25, ",", vbTextCompare), InStrRev(1.25, ",", -1, vbTextCompare)
    Debug.Print InStr(1, "now: 29/02/2024", #2/29/2024#, vbTextCompare)
    Debug.Print InStr(1, ChrW(&HD800) & "9007199254740993,0001", exact, vbTextCompare)
    Debug.Print IsNull(StrComp(Null, 1.25)), IsNull(InStr(1, 1.25, Null, vbTextCompare))
End Sub
"#)
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut French)
        .unwrap();
        assert_eq!(
            result.immediate_output,
            ["0\t0", "0", "2\t2\t2", "3\t2", "6", "2", "True\tTrue"]
        );
    }

    #[test]
    fn concatenation_and_like_use_regional_string_coercion() {
        struct French;
        impl Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let result = parse_module(
            r#"
Sub Run()
    Dim value As Variant, raw As String
    value = CDec("9007199254740993,0001")
    Debug.Print "price=" & 1.25@, value & ":ok", "sci=" & -1.25E+20
    Debug.Print "date=" & #2/29/2024#, "time=" & CDate(-0.25)
    Debug.Print 1.25@ Like "1,2#", value Like "*993,0001", #2/29/2024# Like "29/02/####"
    Debug.Print IsNull(Null & Null), "[" & Null & "]", "[" & Empty & "]", IsNull(Null Like "*")
    raw = ChrW(&HD800) & 1.25@
    Debug.Print AscW(raw), Mid$(raw, 2)
    On Error Resume Next
    value = CVErr(2042) & "x"
    Debug.Print Err.Number
    Err.Clear
    value = Array(1) Like "1"
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut French)
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "price=1,25\t9007199254740993,0001:ok\tsci=-1,25E+20",
                "date=29/02/2024\ttime=06:00:00",
                "True\tTrue\tTrue",
                "True\t[]\t[]\tTrue",
                "-10240\t1,25",
                "13",
                "13",
            ]
        );
    }

    #[test]
    fn localized_relations_use_effective_vba_numeric_types() {
        struct French;
        impl crate::Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let result = crate::parse_module(
            r#"
Option Explicit
Sub Run()
    Dim amount As Currency, exact As Variant, leftValue As Variant, rightValue As Variant
    amount = CCur("1,25")
    exact = CDec("9007199254740993,0001")
    Debug.Print amount = "1,25 €", amount + "2,50 €", VarType(amount - "0,25 €")
    Debug.Print exact = "9007199254740993,0001", exact > "9007199254740993,0000"
    Debug.Print CLng(2) = "2,5", CLng(3) = "2,5", CDbl(1.25) = "1,25"
    Debug.Print CBool("tRuE"), True = "TRUE", False = "0"
    leftValue = amount
    rightValue = "incomparable"
    Debug.Print leftValue < rightValue, rightValue > leftValue
    On Error Resume Next
    Debug.Print CInt(1) = "32768"
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Run", &[], &mut French)
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "True\t3.75\t6",
                "True\tTrue",
                "True\tFalse\tTrue",
                "True\tTrue\tTrue",
                "True\tTrue",
                "6",
            ]
        );
    }

    #[test]
    fn redim_binds_identifier_type_characters() {
        let module = parse_module(
            r#"
Option Explicit
Sub Main()
    ReDim counts%(1 To 2), words$(0)
    counts(1) = 12
    words(0) = 23
    ReDim Preserve counts%(1 To 3)
    Debug.Print VarType(counts), counts(1), counts(3)
    Debug.Print VarType(words), words(0)
    Dim values() As Long
    ReDim values&(0)
    Debug.Print VarType(values)
    Erase counts%, values&
    On Error Resume Next
    Debug.Print UBound(counts)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["8194\t12\t0", "8200\t23", "8195", "9"]
        );
        assert!(parse_module("Sub Main()\nReDim counts%(2) As Integer\nEnd Sub").is_err());
    }

    #[test]
    fn redim_declares_local_arrays_before_the_statement_executes() {
        let module = parse_module(
            r#"
Option Explicit
Private moduleValues() As Long

Sub Main()
    Debug.Print IsArray(words), VarType(words)
    On Error Resume Next
    Debug.Print UBound(words)
    Debug.Print Err.Number
    On Error GoTo 0
    If False Then
        ReDim words$(Bounds())
    End If
    ReDim words(0)
    Debug.Print UBound(words), words(0)
    ReDim moduleValues(3)
    ReDim localValues(1)
    Dim localValues() As Integer
    Debug.Print VarType(localValues)
End Sub

Private Function Bounds() As Long
    Err.Raise 5
End Function

Sub Check()
    Debug.Print UBound(moduleValues)
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(
            session.invoke("Main", &[]).unwrap().immediate_output,
            ["True\t8200", "9", "0\t", "8194"]
        );
        assert_eq!(
            session.invoke("Check", &[]).unwrap().immediate_output,
            ["3"]
        );
    }

    #[test]
    fn resizes_and_erases_qualified_array_variables() {
        let module = parse_module(
            r#"
Sub Main()
    Dim instance As Counter
    Set instance = New Counter
    Call instance.Check()
    ReDim Storage.Values(-1 To 1)
    Storage.Values(1) = 8
    ReDim Preserve Storage.Values(-1 To 3)
    Debug.Print Storage.Values(1), UBound(Storage.Values)
    Erase Storage.Values
    On Error Resume Next
    Debug.Print LBound(Storage.Values)
    Debug.Print Err.Number
    Err.Clear
    ReDim instance.Missing(0 To 2)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        let class = parse_module(
            r#"
Private Data() As Long
Public Sub Check()
    With Me
        ReDim .Data(2 To 3)
        .Data(3) = 14
        ReDim Preserve .Data(2 To 4)
        Debug.Print .Data(3), .Data(4)
        Erase .Data
        On Error Resume Next
        Debug.Print LBound(.Data)
        Debug.Print Err.Number
    End With
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load_with_classes(&[("Counter", class)]).unwrap();
        let mut standard = std::collections::BTreeMap::from([(
            "Storage".into(),
            parse_module("Public Values() As Long")
                .unwrap()
                .load()
                .unwrap(),
        )]);
        let result = session
            .invoke_with_project("Main", &[], &mut standard, &mut crate::host::NoHost)
            .unwrap();
        assert_eq!(result.immediate_output, ["14\t0", "9", "8\t3", "9", "438"]);
    }

    #[test]
    fn reads_writes_and_passes_indexed_class_fields_by_reference() {
        let module = parse_module(
            r#"
Sub Main()
    Dim instance As Counter
    Set instance = New Counter
    instance.Data = Array(5, 6)
    instance.Data(1) = 15
    AddOne instance.Data(1)
    Debug.Print instance.Data(1)
    Call instance.Check()
    On Error Resume Next
    Debug.Print instance.Slots(-1, 6)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print instance.Data(3)
    Debug.Print Err.Number
End Sub

Private Sub AddOne(ByRef item As Variant)
    item = item + 1
End Sub
"#,
        )
        .unwrap();
        let class = parse_module(
            r#"
Public Data As Variant
Private Slots(-2 To -1, 5 To 6) As Long
Private Links(1 To 2) As Counter

Public Sub Check()
    Me.Slots(-1, 6) = 21
    Update Me.Slots(-1, 6)
    Debug.Print Me.Slots(-1, 6), Slots(-1, 5)
    Set Me.Links(1) = New Counter
    Debug.Print Me.Links(1) Is Nothing
    Set Me.Links(1) = Nothing
    Debug.Print Me.Links(1) Is Nothing
End Sub

Private Sub Update(ByRef item As Long)
    item = item + 1
End Sub
"#,
        )
        .unwrap();
        let output = module
            .load_with_classes(&[("Counter", class)])
            .unwrap()
            .invoke("Main", &[])
            .unwrap()
            .immediate_output;
        assert_eq!(output, ["16", "22\t0", "False", "True", "438", "9"]);
    }

    #[test]
    fn sets_object_fields_and_rejects_mismatched_class_assignments() {
        let module = parse_module(
            r#"
Sub Main()
    Dim a As Node, b As Node
    Set a = New Node
    Set b = New Node
    Set a.NextNode = b
    Set b.NextNode = a
    Debug.Print a.NextNode Is b, b.NextNode Is a
    Set a.NextNode = Nothing
    Debug.Print a.NextNode Is Nothing
End Sub
Sub Invalid()
    Dim a As Node
    Set a = New Other
End Sub
"#,
        )
        .unwrap();
        let node = parse_module("Public NextNode As Node").unwrap();
        let other = parse_module("Public Name As String").unwrap();
        let mut session = module
            .load_with_classes(&[("Node", node), ("Other", other)])
            .unwrap();
        assert_eq!(
            session.invoke("Main", &[]).unwrap().immediate_output,
            ["True\tTrue", "True"]
        );
        assert_eq!(session.invoke("Invalid", &[]).unwrap_err().number, 13);
    }

    #[test]
    fn executes_typed_functions_and_module_state_with_byref_arguments() {
        let module = parse_module(
            r#"
Attribute VB_Name = "Probe"
Option Explicit
Private total As Long

Public Function RunProbe(ByVal amount As Long) As Long
    Dim n As Long
    n = amount
    Call AddOne(n)
    Call AddOne((n))
    total = total + n
    RunProbe = total
End Function

Private Sub AddOne(ByRef number As Long)
    number = number + 1
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(
            session.invoke("RUNPROBE", &[Value::Long(7)]).unwrap().value,
            Value::Long(8)
        );
        assert_eq!(
            session.invoke("RunProbe", &[Value::Long(4)]).unwrap().value,
            Value::Long(13)
        );
        assert_eq!(session.invoke("RunProbe", &[]).unwrap_err().number, 450);
    }

    #[test]
    fn static_locals_survive_calls_and_are_shared_by_recursive_frames() {
        let module = parse_module(
            r#"
Option Explicit

Function CountDown(ByVal n As Long) As Long
    Static counter As Long
    Dim transient As Long
    transient = transient + 1
    counter = counter + transient
    If n > 0 Then CountDown = CountDown(n - 1)
    CountDown = counter
End Function

Function Unrelated() As Long
    Static counter As Long
    counter = counter + 1
    Unrelated = counter
End Function
"#,
        )
        .unwrap();
        let mut first = module.load().unwrap();
        let mut second = module.load().unwrap();
        assert_eq!(
            first.invoke("CountDown", &[Value::Long(2)]).unwrap().value,
            Value::Long(3)
        );
        assert_eq!(
            first.invoke("CountDown", &[Value::Long(0)]).unwrap().value,
            Value::Long(4)
        );
        assert_eq!(
            first.invoke("Unrelated", &[]).unwrap().value,
            Value::Long(1)
        );
        assert_eq!(
            second.invoke("CountDown", &[Value::Long(0)]).unwrap().value,
            Value::Long(1)
        );
    }

    #[test]
    fn trailing_static_and_dim_shared_use_existing_procedure_storage_rules() {
        let module = parse_module(
            r#"
Option Explicit
Private Function Increment() As Long Static
    Dim Shared total As Long
    total = total + 1
    Increment = total
End Function
Private Sub AddOne(ByRef result As Long) Static
    Dim Shared As Long
    Shared = Shared + 1
    result = Shared
End Sub
Private Property Get Counter() As Long Static
    Dim getterCalls As Long
    getterCalls = getterCalls + 1
    Counter = getterCalls
End Property
Private Property Let Counter(ByVal amount As Long) Static
    Dim setterSum As Long
    setterSum = setterSum + amount
    Debug.Print setterSum
End Property
Private Function Temporary() As Long
    Dim Shared total As Long
    total = total + 1
    Temporary = total
End Function
Sub Example()
    Dim value As Long
    AddOne value
    Debug.Print Increment(), Counter, Temporary(), value
    Counter = 5
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        for expected in [["1\t1\t1\t1", "5"], ["2\t2\t1\t2", "10"]] {
            assert_eq!(
                session.invoke("Example", &[]).unwrap().immediate_output,
                expected
            );
        }
        let source = "Private Static Function Increment() As Long Static\nEnd Function\n";
        let Err(error) = parse_module(source) else {
            panic!("Static cannot appear in both positions");
        };
        assert_eq!(&source[error.range.start..error.range.end], "Static");
        assert!(error.message.contains("Static only once"));
    }

    #[test]
    fn rejects_static_declaration_that_reuses_a_parameter_name() {
        let module =
            parse_module("Sub Example(ByVal count As Long)\nStatic count As Long\nEnd Sub")
                .unwrap();
        let diagnostic = module.validate_declarations(&[]).unwrap_err();
        assert_eq!(diagnostic.range.line, 2);
        assert_eq!(diagnostic.message, "Duplicate declaration count");
        let error = module
            .load()
            .unwrap()
            .invoke("Example", &[Value::Long(1)])
            .unwrap_err();
        assert_eq!(error.range.unwrap().line, 2);
        assert_eq!(error.message, "Duplicate declaration count");
    }

    #[test]
    fn checks_duplicate_declarations_in_unreached_procedure_blocks() {
        let source = r#"
Public count As Long
Sub Unused(ByVal enabled As Boolean)
    If enabled Then
        Dim count As Integer
    Else
        Do While False
            Static COUNT As Long
        Loop
    End If
End Sub
"#;
        let module = parse_module(source).unwrap();
        let diagnostic = module.validate_declarations(&[]).unwrap_err();
        assert_eq!(
            &source[diagnostic.range.start..diagnostic.range.end],
            "COUNT As Long"
        );
        assert_eq!(diagnostic.message, "Duplicate declaration count");
        assert!(
            parse_module(&source.replace("Static COUNT", "Static otherCount"))
                .unwrap()
                .validate_declarations(&[])
                .is_ok()
        );
    }

    #[test]
    fn evaluates_loop_bounds_integer_arithmetic_and_branch_precedence() {
        let module = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim i As Integer, sum As Long
    For i = 3 To 1 Step -1
        If i = 2 Then
            sum = sum + 10
        Else
            sum = sum + i
        End If
    Next i
    If Not sum = 14 Then Debug.Print "mismatch" Else Debug.Print sum, i
    Debug.Print 2 ^ 3 + 1, 5 \ 2, 5 Mod 2, CInt(2.5)
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["14\t0", "9\t2\t1\t2"]
        );
    }

    #[test]
    fn vba_debug_print_positions_output_and_continues_a_pending_line() {
        let module = parse_module(
            r#"
Sub Main()
    Debug.Print "A"; Spc(2.5); "B"; Spc(-3); "C"
    Debug.Print Tab(4) "x"; Tab(2); "y"
    Debug.Print Tab(-4); "z"
    Debug.Print "a"; Tab; "b"
    Debug.Print "first";
    Debug.Print "second"
    Debug.Print "c",
    Debug.Print "d"
    Debug.Print
    Debug.Print Tab(32767); "X"
    On Error Resume Next
    Debug.Print Spc(32768)
    Debug.Print Err.Number
    If True Then Debug.Print "inline"; Spc(1); "else branch" Else Debug.Print "unexpected"
    Debug.Print "unterminated";
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(
            &result.immediate_output[..9],
            [
                "A  BC",
                "   x",
                " y",
                "z",
                "a             b",
                "firstsecond",
                "c\td",
                "",
                &format!("{}X", " ".repeat(32766))
            ]
        );
        assert_eq!(
            &result.immediate_output[9..],
            ["6", "inline else branch", "unterminated"]
        );

        assert!(parse_module("Sub Main()\nDebug.Print Tab()\nEnd Sub").is_err());
        assert!(parse_module("Sub Main()\nDebug.Print Spc\nEnd Sub").is_err());

        let oversized =
            parse_module("Sub Main()\nFor i = 1 To 40\nDebug.Print Spc(32767);\nNext\nEnd Sub")
                .unwrap();
        assert_eq!(
            oversized
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap_err()
                .number,
            14
        );
    }

    #[test]
    fn executes_pretest_posttest_and_nested_loop_exits() {
        let module = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim count As Long, i As Long
    Do While Null
        count = 100
    Loop
    Do Until count = 2
        count = count + 1
    Loop
    Do
        count = count + 3
    Loop While False
    For i = 1 To 2
        Do
            If count = 5 Then Exit For
        Loop
    Next i
    Do
        For i = 1 To 2
            Exit Do
        Next i
        count = 100
    Loop
    Do
        Do
            Exit Do
        Loop
        count = count + 1
    Loop Until count = 6
    Debug.Print count, i
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["6\t1"]
        );
    }

    #[test]
    fn closes_directly_nested_for_loops_with_one_next_statement() {
        let module = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim total As Long, i As Long, k As Long, item As Variant
    For i = 1 To 2
        For Each item In Array(10, 20)
            For k = 1 To 3
                If k = 2 Then Exit For
                total = total + i * 100 + item + k
            Next K, item, I: Debug.Print total
    For i = 1 To 2
        For k = 2 To 1
            total = -1
        Next k, i
    Debug.Print total, i
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["664", "664\t3"]
        );

        for body in [
            "For i = 1 To 2\nFor j = 1 To 2\nNext i, j",
            "For i = 1 To 2\nNext i, j",
            "For i = 1 To 2\nFor j = 1 To 2\nNext , i",
            "For i = 1 To 2\nFor j = 1 To 2\nNext j,",
            "For i = 1 To 2\nIf True Then\nFor j = 1 To 2\nNext j, i\nEnd If",
        ] {
            assert!(parse_module(&format!("Sub Main()\n{body}\nEnd Sub")).is_err());
        }
    }

    #[test]
    fn chooses_one_elseif_branch_and_runs_every_statement_of_the_inline_branch() {
        let module = parse_module(
            r#"
Sub Main()
    Dim result As Long
    If Null Then
        result = -1
    ElseIf 2 > 1 Then
        result = 4
    ElseIf 1 / 0 Then
        result = -2
    Else
        result = -3
    End If
    If result = 4 Then result = 5: result = result * 2 Else result = 6: result = 7
    If False Then result = 8: result = 9 Else result = result + 1: result = result * 2
    Debug.Print result
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["22"]
        );
    }

    #[test]
    fn while_wend_rechecks_condition_and_propagates_exit_to_enclosing_do() {
        let module = parse_module(
            r#"
Sub Main()
    Dim i As Long
    While Null
        i = 100
    Wend
    Do
        While i < 4
            i = i + 1
            If i = 2 Then Exit Do
        Wend
        i = 100
    Loop
    Debug.Print i
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["2"]
        );

        let invalid = "Sub Main()\nWhile True\nExit Do\nWend\nEnd Sub";
        assert!(parse_module(invalid).is_err());
    }

    #[test]
    fn rejects_misplaced_loop_exits_and_bounds_unconditional_loops() {
        let invalid = [
            "Sub Main()\nExit Do\nEnd Sub",
            "Sub Main()\nDo While True\nExit Do\nLoop Until False\nEnd Sub",
            "Sub Main()\nDo\nExit For\nLoop\nEnd Sub",
            "Function Main()\nExit Sub\nEnd Function",
        ];
        for source in invalid {
            assert!(parse_module(source).is_err(), "{source}");
        }

        let empty_loop = parse_module("Sub Main()\nDo\nLoop\nEnd Sub").unwrap();
        let error = empty_loop.load().unwrap().invoke("Main", &[]).unwrap_err();
        assert_eq!(error.range.unwrap().line, 2);
        assert_eq!(error.number, 28);
        assert_eq!(error.message, "Execution limit exceeded");
    }

    #[test]
    fn host_value_setters_retain_references_only_for_opted_in_members() {
        use super::{HostError, ObjectHandle};

        const RANGE: ObjectHandle = ObjectHandle(1);
        const SERIES: ObjectHandle = ObjectHandle(2);
        const OTHER: ObjectHandle = ObjectHandle(3);

        #[derive(Default)]
        struct ChartHost {
            defaults_read: usize,
            assignments: Vec<(ObjectHandle, String, Value)>,
        }
        impl Host for ChartHost {
            fn object_type(&self, handle: ObjectHandle) -> Option<&'static str> {
                match handle {
                    RANGE => Some("Range"),
                    SERIES => Some("Series"),
                    OTHER => Some("Worksheet"),
                    _ => None,
                }
            }

            fn object_setter_receiver_class(
                &self,
                name: &str,
                source: ObjectHandle,
            ) -> Option<&'static str> {
                (source == RANGE && matches!(name, "values" | "xvalues")).then_some("Series")
            }

            fn global(&mut self, name: &str, _: &[Value]) -> Result<Option<Value>, HostError> {
                let handle = match name {
                    "sourcerange" => RANGE,
                    "chartseries" => SERIES,
                    "otherreceiver" => OTHER,
                    _ => return Ok(None),
                };
                Ok(Some(Value::Object(handle)))
            }

            fn member(
                &mut self,
                handle: ObjectHandle,
                name: &str,
                _: &[Value],
            ) -> Result<Option<Value>, HostError> {
                if handle == RANGE && name == "value" {
                    self.defaults_read += 1;
                    Ok(Some(Value::Integer(42)))
                } else {
                    Ok(None)
                }
            }

            fn set_member(
                &mut self,
                receiver: ObjectHandle,
                name: &str,
                _: &[Value],
                value: Value,
            ) -> Result<(), HostError> {
                self.assignments.push((receiver, name.into(), value));
                Ok(())
            }
        }

        let class = parse_module(
            r#"
Private lastValue As Variant
Public Property Let Values(ByVal source As Variant)
    lastValue = source
End Property
Public Property Get Stored() As Variant
    Stored = lastValue
End Property
"#,
        )
        .unwrap();
        let module = parse_module(
            r#"
Sub Run()
    Dim plotted As Series, late As Object, other As Object, custom As Probe, result As Long
    Set plotted = ChartSeries()
    Set late = ChartSeries()
    Set other = OtherReceiver()
    Set custom = New Probe
    plotted.Values = SourceRange()
    late.XValues = SourceRange()
    other.Values = SourceRange()
    custom.Values = SourceRange()
    plotted.MarkerSize = SourceRange()
    CallByName plotted, "Values", vbLet, SourceRange()
    With plotted
        .Values = SourceRange()
    End With
    result = SourceRange()
    Debug.Print result, custom.Stored
End Sub
"#,
        )
        .unwrap();
        let mut host = ChartHost::default();
        let result = module
            .load_with_classes(&[("Probe", class)])
            .unwrap()
            .invoke_with_host("Run", &[], &mut host)
            .unwrap();
        assert_eq!(result.immediate_output, ["42\t42"]);
        assert_eq!(host.defaults_read, 4);
        assert_eq!(
            host.assignments,
            [
                (SERIES, "values".into(), Value::Object(RANGE)),
                (SERIES, "xvalues".into(), Value::Object(RANGE)),
                (OTHER, "values".into(), Value::Integer(42)),
                (SERIES, "markersize".into(), Value::Integer(42)),
                (SERIES, "values".into(), Value::Object(RANGE)),
                (SERIES, "values".into(), Value::Object(RANGE)),
            ]
        );
    }

    #[test]
    fn reads_and_writes_object_members_through_the_explicit_host() {
        use super::{Host, HostError, ObjectHandle};
        struct TestHost([Value; 2]);

        impl Host for TestHost {
            fn global(
                &mut self,
                name: &str,
                arguments: &[Value],
            ) -> Result<Option<Value>, HostError> {
                match (name, arguments) {
                    ("cell", [Value::Integer(index @ 1..=2)]) => {
                        Ok(Some(Value::Object(ObjectHandle((*index - 1) as u64))))
                    }
                    _ => Ok(None),
                }
            }
            fn member(
                &mut self,
                object: ObjectHandle,
                name: &str,
                arguments: &[Value],
            ) -> Result<Option<Value>, HostError> {
                if name == "value" && arguments.is_empty() {
                    Ok(self.0.get(object.0 as usize).cloned())
                } else {
                    Ok(None)
                }
            }
            fn default_member(
                &mut self,
                object: ObjectHandle,
                arguments: &[Value],
            ) -> Result<Option<Value>, HostError> {
                if arguments == [Value::Integer(1)] {
                    self.member(object, "value", &[])
                } else {
                    Ok(None)
                }
            }
            fn set_default_member(
                &mut self,
                object: ObjectHandle,
                arguments: &[Value],
                value: Value,
            ) -> Result<(), HostError> {
                if arguments == [Value::Integer(1)] {
                    self.set_member(object, "value", &[], value)
                } else {
                    Err(HostError::new(438, "Test object has no such index"))
                }
            }
            fn set_member(
                &mut self,
                object: ObjectHandle,
                name: &str,
                arguments: &[Value],
                value: Value,
            ) -> Result<(), HostError> {
                if name == "value"
                    && arguments.is_empty()
                    && let Some(slot) = self.0.get_mut(object.0 as usize)
                {
                    *slot = value;
                    Ok(())
                } else {
                    Err(HostError::new(438, "Test object has no such property"))
                }
            }
        }

        let module = parse_module(
            r#"
Sub Main()
    Dim stored As Object
    Cell(1).Value = 7
    Cell(2) = Cell(1) + 2
    Set stored = Cell(2)
    stored(1) = stored(1) + 1
    Debug.Print Cell(2)
End Sub
"#,
        )
        .unwrap();
        let mut host = TestHost([Value::Empty, Value::Empty]);
        let result = module
            .load()
            .unwrap()
            .invoke_with_host("Main", &[], &mut host)
            .unwrap();
        assert_eq!(result.immediate_output, ["10"]);
        assert_eq!(host.0, [Value::Integer(7), Value::Integer(10)]);
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap_err()
                .number,
            35
        );
    }

    #[test]
    fn inspects_variant_types_and_trims_vba_spaces() {
        let module = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim data As Variant
    Debug.Print IsEmpty(data), IsNull(data), VarType(data)
    data = Null
    Debug.Print IsEmpty(data), IsNull(Trim(data)), VarType(data)
    Debug.Print VarType(12), VarType(CLng(12)), VarType(12#), VarType(True), VarType("")
    Debug.Print "[" & Trim("  語  ") & "]", "[" & LTrim("  x  ") & "]", "[" & RTrim("  x  ") & "]"
    Debug.Print VarType(vbNullString) = vbString, VarType(Null) = vbNull, "x" & vbTab & "y"
End Sub
Sub Invalid()
    Debug.Print Trim("first", "second")
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(
            session.invoke("Main", &[]).unwrap().immediate_output,
            [
                "True\tFalse\t0",
                "False\tTrue\t1",
                "2\t3\t5\t11\t8",
                "[語]\t[x  ]\t[  x]",
                "True\tTrue\tx\ty"
            ]
        );
        assert_eq!(session.invoke("Invalid", &[]).unwrap_err().number, 450);
    }

    #[test]
    fn reports_source_positions_and_bounds_recursion() {
        let module =
            parse_module("Option Explicit\nSub Main()\n    missing = 2\nEnd Sub\n").unwrap();
        let error = module.load().unwrap().invoke("Main", &[]).unwrap_err();
        assert_eq!(error.range.unwrap().line, 3);
        assert_eq!(error.number, 35);

        let module = parse_module("Sub Main()\n    Main\nEnd Sub\n").unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap_err()
                .number,
            28
        );
    }
    #[test]
    fn recursive_function_assignment_respects_the_procedure_depth_limit() {
        let source = r#"
Function CountDown(ByVal depth As Long) As Long
    If depth = 0 Then
        CountDown = 42
    Else
        CountDown = 1 + CountDown(depth - 1)
    End If
End Function
"#;
        let mut session = parse_module(source).unwrap().load().unwrap();
        assert_eq!(
            session
                .invoke("CountDown", &[Value::Long(47)])
                .unwrap()
                .value,
            Value::Long(89)
        );
        let error = session.invoke("CountDown", &[Value::Long(48)]).unwrap_err();
        assert_eq!(error.number, 28);
        assert_eq!(error.range.unwrap().line, 6);
    }

    #[test]
    fn resolves_qualified_vba_intrinsics_across_procedure_name_collisions() {
        let module = parse_module(
            r#"
Option Explicit
Function Trim(ByVal text As String) As String
    Trim = "local:" & text
End Function
Sub Main()
    Debug.Print Trim(" hi ")
    Debug.Print VBA.Trim(" hi ")
    Debug.Print vBa.CLng(2.5)
    Debug.Print VBA.IsNull(Null)
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(result.immediate_output, ["local: hi ", "hi", "2", "True"]);
    }
    #[test]
    fn jumps_to_named_and_numbered_labels_within_a_procedure() {
        let module = parse_module(
            r#"
Option Explicit
Sub Main()
    Dim n As Long
retry:
    n = n + 1
    If n < 3 Then Go To RETRY
    For n = 1 To 10
        GoTo 0100
    Next
    Debug.Print "skipped"
100 Debug.Print n
    GoTo finished
    Debug.Print "skipped again"
finished: Debug.Print "done"
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(result.immediate_output, ["1", "done"]);
    }

    #[test]
    fn diagnoses_duplicate_and_missing_jump_labels() {
        for (code, expected) in [
            (
                "start:
START:",
                "Duplicate VBA label",
            ),
            ("GoTo undefined", "VBA jump target"),
        ] {
            let error = parse_module(&format!(
                "Sub Main()
{code}
End Sub"
            ))
            .err()
            .unwrap();
            assert!(error.message.contains(expected), "{error:?}");
        }
    }
    #[test]
    fn label_error_handlers_propagate_errors_to_inactive_callers_and_resume_at_labels() {
        let module = parse_module(
            r#"
Sub Main()
    On Error GoTo outer
    Call Inner
    Debug.Print "skipped"
again:
    Debug.Print Err.Number
    Call Inner
    Exit Sub
outer:
    Static calls As Long
    calls = calls + 1
    Debug.Print Err.Number
    If calls = 1 Then Resume again
End Sub

Sub Inner()
    On Error GoTo 100
    If True Then
        Debug.Print 1 / 0
    End If
    Exit Sub
100 Debug.Print Err.Number
    Debug.Print CInt(999999)
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(result.immediate_output, ["11", "6", "0", "11", "6"]);
    }

    #[test]
    fn mid_assignment_preserves_length_and_resolves_array_indices_once() {
        let module = parse_module(
            r#"
Private indexCalls As Long
Sub Main()
    Dim text As String
    Dim values(0) As String
    Dim fixed As String * 5
    text = "abcde"
    Mid(text, 2, 2) = "日本語"
    Debug.Print text
    Mid$(text, 5) = "xyz"
    Debug.Print text
    values(0) = "abcd"
    Mid(values(NextIndex()), 2) = "XY"
    Debug.Print values(0), indexCalls
    fixed = "A"
    MidB(fixed, 3, 1) = "B"
    Debug.Print "[" & fixed & "]"
    On Error Resume Next
    Mid(text, 6) = "!"
    Debug.Print Err.Number, text
    Err.Clear
    Mid(text, 1, -1) = "?"
    Debug.Print Err.Number, text
    Mid(text, 1, 0) = "?"
    Debug.Print text
End Sub
Function NextIndex() As Long
    indexCalls = indexCalls + 1
End Function
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            [
                "a日本de",
                "a日本dx",
                "aXYd\t1",
                "[AB   ]",
                "5\ta日本dx",
                "5\ta日本dx",
                "a日本dx"
            ]
        );
    }

    #[test]
    fn mid_assignment_updates_bound_class_fields() {
        let class = parse_module("Public Text As String").unwrap();
        let module = parse_module(
            r#"
Sub Main()
    Dim item As Example
    Set item = New Example
    With item
        .Text = "cat"
        Mid(.Text, 1, 1) = "b"
        Mid(item.Text, 3, 1) = "d"
        Debug.Print .Text
    End With
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load_with_classes(&[("Example", class)])
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["bad"]
        );
    }

    #[test]
    fn resumes_the_failing_statement_without_restarting_enclosing_blocks() {
        let result = parse_module(include_str!("../tests/fixtures/resume_statement.bas"))
            .unwrap()
            .load()
            .unwrap()
            .invoke("ResumeStatementCheck", &[])
            .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "before retry",
                "handler\t11",
                "4",
                "before skip",
                "handler\t53",
                "after skip",
                "handler\t13",
                "after call\t0",
            ]
        );
    }

    #[test]
    fn resumes_a_faulting_posttest_condition_without_repeating_the_loop_body() {
        let module = parse_module(
            r#"
Option Explicit

Sub RetryCondition()
    Dim runs As Long, attempts As Long
    On Error GoTo Recover
    Do
        runs = runs + 1
    Loop While Posttest(attempts)
    Debug.Print runs, attempts, Err.Number
    Exit Sub
Recover:
    Debug.Print "retry", Err.Number
    Resume 0
End Sub

Sub SkipCondition()
    Dim runs As Long, attempts As Long
    On Error GoTo Recover
    Do
        runs = runs + 1
    Loop Until Posttest(attempts)
    Debug.Print runs, attempts, Err.Number
    Exit Sub
Recover:
    Debug.Print "skip", Err.Number
    Resume Next
End Sub

Private Function Posttest(ByRef attempts As Long) As Boolean
    attempts = attempts + 1
    If attempts = 1 Then Err.Raise 7
End Function
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(
            session
                .invoke("RetryCondition", &[])
                .unwrap()
                .immediate_output,
            ["retry\t7", "1\t2\t0"]
        );
        assert_eq!(
            session
                .invoke("SkipCondition", &[])
                .unwrap()
                .immediate_output,
            ["skip\t7", "1\t1\t0"]
        );
    }

    #[test]
    fn resumes_with_the_original_receiver_and_can_leave_the_suspended_block() {
        let class = parse_module("Public Amount As Long").unwrap();
        let module = parse_module(
            r#"
Sub Main()
    Dim outer As Example, inner As Example
    Set outer = New Example
    Set inner = New Example
    On Error GoTo Correct
    With outer
        .Amount = 10
        With inner
            .Amount = 12 / .Amount
            Debug.Print .Amount
            Error 53
        End With
        Debug.Print "unreachable"
    End With
Finished:
    With outer
        Debug.Print .Amount
    End With
    Exit Sub
Correct:
    If Err.Number = 11 Then
        With inner
            .Amount = 4
        End With
        Resume
    End If
    Resume Finished
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load_with_classes(&[("Example", class)])
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["3", "10"]
        );
    }

    #[test]
    fn error_handler_return_can_use_a_pending_gosub() {
        let module = parse_module(
            r#"
Sub Main()
    On Error GoTo Recover
    GoSub Worker
    Debug.Print "returned"
    Exit Sub
Worker:
    If True Then Error 53
    Exit Sub
Recover:
    Debug.Print Err.Number
    Return
End Sub
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap()
                .immediate_output,
            ["53", "returned"]
        );
    }

    #[test]
    fn reports_resume_without_an_active_error_and_missing_handler_labels() {
        let module = parse_module(
            "Sub Main()
Resume Done
Done:
End Sub",
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Main", &[])
                .unwrap_err()
                .number,
            20
        );
        let invalid = parse_module(
            "Sub Main()
On Error GoTo Missing
End Sub",
        );
        assert!(
            invalid
                .err()
                .unwrap()
                .message
                .contains("label in the procedure")
        );
    }
    #[test]
    fn jumps_to_nested_error_handlers_and_resumes_at_nested_destinations() {
        let module = parse_module(
            r#"
Sub Run()
    On Error GoTo handler
    Err.Raise 5
    Debug.Print "unreachable"
    Exit Sub
    If False Then
handler:
        Debug.Print "handled", Err.Number
        Resume recovered
    End If
    Select Case FailingSelector()
        Case 1
recovered:
            Debug.Print "resumed", Err.Number
    End Select
    Debug.Print "done"
End Sub
Private Function FailingSelector() As Long
    Err.Raise 53
End Function
"#,
        )
        .unwrap();
        assert_eq!(
            module
                .load()
                .unwrap()
                .invoke("Run", &[])
                .unwrap()
                .immediate_output,
            ["handled\t5", "resumed\t0", "done"]
        );
    }

    #[test]
    fn returns_to_a_nested_gosub_caller_after_the_subroutine_leaves_its_block() {
        let module = parse_module(
            r#"
Sub Run()
    If True Then
        GoSub subroutine
        Debug.Print "resumed"
        Exit Sub
subroutine:
        GoTo outside
    End If
outside:
    Return
End Sub

Sub Unmatched()
    On Error Resume Next
    GoTo unmatchedReturn
    If False Then
unmatchedReturn:
        Return
        Debug.Print Err.Number
    End If
    Debug.Print "after"
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(
            session.invoke("Run", &[]).unwrap().immediate_output,
            ["resumed"]
        );
        assert_eq!(
            session.invoke("Unmatched", &[]).unwrap().immediate_output,
            ["3", "after"]
        );
    }

    #[test]
    fn reenters_with_using_the_saved_receiver_and_errors_when_it_was_never_set() {
        let class = parse_module("Public Count As Long").unwrap();
        let module = parse_module(
            r#"
Sub Reenter()
    With New Counter
        .Count = 9
        GoTo outside
inside:
        Debug.Print .Count
    End With
    Debug.Print "closed"
    Exit Sub
outside:
    GoTo inside
End Sub

Sub Uninitialized()
    On Error Resume Next
    GoTo noReceiver
    With FailingObject()
noReceiver:
        Debug.Print .Count
        Debug.Print Err.Number
    End With
End Sub

Private Function FailingObject() As Counter
    Err.Raise 5
End Function
"#,
        )
        .unwrap();
        let mut session = module.load_with_classes(&[("Counter", class)]).unwrap();
        assert_eq!(
            session.invoke("Reenter", &[]).unwrap().immediate_output,
            ["9", "closed"]
        );
        assert_eq!(
            session
                .invoke("Uninitialized", &[])
                .unwrap()
                .immediate_output,
            ["91"]
        );
    }

    #[test]
    fn reenters_a_for_each_body_without_reevaluating_the_collection() {
        let module = parse_module(
            r#"
Sub Reenter()
    Dim item As Variant, values As Variant
    values = Array(1, 2, 3)
    For Each item In values
        If item = 1 Then GoTo outside
backIn:
        Debug.Print item
    Next
    Exit Sub
outside:
    values = Array(9)
    GoTo backIn
End Sub

Sub Uninitialized()
    On Error Resume Next
    GoTo skipHeader
    For Each item In FailingCollection()
skipHeader:
        item = 5
        Debug.Print item
    Next
    Debug.Print Err.Number
End Sub

Private Function FailingCollection() As Variant
    Err.Raise 5
End Function
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(
            session.invoke("Reenter", &[]).unwrap().immediate_output,
            ["1", "2", "3"]
        );
        assert_eq!(
            session
                .invoke("Uninitialized", &[])
                .unwrap()
                .immediate_output,
            ["5", "92"]
        );
    }

    #[test]
    fn reenters_a_for_body_with_saved_bounds_and_handles_uninitialized_next() {
        let module = parse_module(
            r#"
Sub Reenter()
    Dim n As Long
    For n = 1 To 3
        If n = 1 Then GoTo outside
backIn:
        Debug.Print n
    Next n
    Exit Sub
outside:
    On 1 GoTo backIn
End Sub

Sub Uninitialized()
    On Error Resume Next
    GoTo skipHeader
    For n = FailingHeader() To 4
        Debug.Print "unreachable"
skipHeader:
        Debug.Print "body"
    Next n
    Debug.Print Err.Number
End Sub

Private Function FailingHeader() As Long
    Err.Raise 5
End Function
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(
            session.invoke("Reenter", &[]).unwrap().immediate_output,
            ["1", "2", "3"]
        );
        assert_eq!(
            session
                .invoke("Uninitialized", &[])
                .unwrap()
                .immediate_output,
            ["body", "92"]
        );
    }

    #[test]
    fn enters_do_and_while_bodies_then_runs_the_remaining_loop_checks() {
        let module = parse_module(
            r#"
Sub Run()
    Dim stepCount As Long
    GoTo preEntry
    Do While stepCount < 2
        Debug.Print "pre-start"
preEntry:
        stepCount = stepCount + 1
        Debug.Print "pre", stepCount
    Loop

    On 1 GoTo postEntry
    Do
        Debug.Print "unreachable"
postEntry:
        Debug.Print "post"
    Loop Until stepCount = 2

    GoSub whileEntry
    Debug.Print "after return"
    Exit Sub

    While False
        Debug.Print "unreachable"
whileEntry:
        Debug.Print "while"
        Return
    Wend
End Sub

Sub WithLoopError()
    On Error Resume Next
    GoTo body
    Do While FailingCondition()
body:
        Debug.Print "body"
    Loop
    Debug.Print Err.Number
End Sub

Private Function FailingCondition() As Boolean
    Err.Raise 5
End Function
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(
            session.invoke("Run", &[]).unwrap().immediate_output,
            [
                "pre\t1",
                "pre-start",
                "pre\t2",
                "post",
                "while",
                "after return"
            ]
        );
        assert_eq!(
            session
                .invoke("WithLoopError", &[])
                .unwrap()
                .immediate_output,
            ["body", "5"]
        );
    }

    #[test]
    fn enters_nested_if_and_select_labels_without_running_their_selectors() {
        let code = r#"
Sub Main()
    On 1 GoTo start
    If FailingSelector() Then
        Debug.Print "skipped"
start:
        Debug.Print "start"
        On 2 GoSub other, chosen
        Debug.Print "returned"
        GoTo done
    End If
    Select Case FailingSelector()
        Case 1
other:
            Debug.Print "wrong target"
            Return
        Case 2
            If FailingSelector() Then
chosen:
                Debug.Print "chosen"
                GoSub leaf
                Return
            End If
    End Select
    If FailingSelector() Then
leaf:
        Debug.Print "leaf"
        Return
    End If
    If FailingSelector() Then
        Debug.Print "skipped"
    Else
done:
        Debug.Print "done"
    End If
    Debug.Print "after"
End Sub

Private Function FailingSelector() As Integer
    Err.Raise 5
End Function
"#;
        let output = parse_module(code)
            .unwrap()
            .load()
            .unwrap()
            .invoke("Main", &[])
            .unwrap()
            .immediate_output;
        assert_eq!(
            output,
            ["start", "chosen", "leaf", "returned", "done", "after"]
        );
    }

    #[test]
    fn gosub_from_a_nested_block_restores_the_loop_and_with_receiver() {
        let class = parse_module("Public Amount As Long").unwrap();
        let module = parse_module(
            r#"
Sub Main()
    Dim value As Example, i As Long
    Set value = New Example
    With value
        For i = 1 To 2
            .Amount = i * 10
            If i = 1 Then Go Sub Work
            On i GoSub Skip, Work
            Debug.Print .Amount
        Next i
    End With
    Exit Sub
Work:
    value.Amount = value.Amount + 3
    Return
Skip:
    Return
End Sub

Sub Cycle()
    GoSub Reenter
    Exit Sub
Reenter:
    If True Then GoSub Reenter
    Return
End Sub

Sub HandlerCycle()
    On Error GoTo Handler
    Error 53
    Exit Sub
Handler:
    HandlerCycle
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load_with_classes(&[("Example", class)]).unwrap();
        assert_eq!(
            session.invoke("Main", &[]).unwrap().immediate_output,
            ["13", "23"]
        );
        assert_eq!(session.invoke("Cycle", &[]).unwrap_err().number, 28);
        assert_eq!(session.invoke("HandlerCycle", &[]).unwrap_err().number, 28);
    }

    #[test]
    fn returns_from_nested_gosub_in_reverse_order() {
        let module = parse_module(
            r#"
Sub Main()
    GoSub first
    Debug.Print "main"
    Exit Sub
first:
    GoSub 200
    Debug.Print "first"
    If True Then Return
200 Debug.Print "second"
    Return
End Sub
"#,
        )
        .unwrap();
        let result = module.load().unwrap().invoke("Main", &[]).unwrap();
        assert_eq!(result.immediate_output, ["second", "first", "main"]);
    }

    #[test]
    fn reports_unmatched_return_and_bounds_recursive_gosub() {
        let module = parse_module(
            r#"
Sub Unmatched()
    On Error Resume Next
    Return
    Debug.Print Err.Number
End Sub
Sub Bounded()
recurse:
    GoSub recurse
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        assert_eq!(
            session.invoke("Unmatched", &[]).unwrap().immediate_output,
            ["3"]
        );
        assert_eq!(session.invoke("Bounded", &[]).unwrap_err().number, 28);
    }
    #[test]
    fn checks_the_library_name_for_qualified_host_types() {
        let valid = parse_module(
            "Sub Probe()
Dim r As Excel.Range
Dim c As MSForms.Controls
End Sub",
        )
        .unwrap();
        assert!(valid.load().is_ok());
        let wrong_library = parse_module(
            "Sub Probe()
Dim r As MSForms.Range
End Sub",
        )
        .unwrap();
        let error = wrong_library.load().err().unwrap();
        assert_eq!(error.number, 35);
        assert!(error.message.contains("msforms.range"));
    }
    #[test]
    fn tracing_records_nested_calls_and_errors_without_changing_results() {
        use super::TraceKind;
        let module = parse_module(
            r#"
Attribute VB_Name = "Probe"
Sub Main()
    On Error Resume Next
    Call Fail
    Debug.Print Err.Number
End Sub
Sub Fail()
    Debug.Print 1 / 0
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        session.set_tracing(true);
        assert_eq!(
            session.invoke("Main", &[]).unwrap().immediate_output,
            ["11"]
        );
        let trace = session.execution_trace().unwrap();
        assert_eq!(trace.events[0].kind, TraceKind::Call);
        assert_eq!(trace.events[0].module.as_deref(), Some("Probe"));
        assert!(
            trace
                .events
                .iter()
                .any(|event| event.depth == 1 && event.kind == TraceKind::Error(11))
        );
        assert_eq!(trace.events.last().unwrap().kind, TraceKind::Return);
        session.set_tracing(false);
        session.invoke("Main", &[]).unwrap();
        assert!(session.execution_trace().is_none());
    }

    #[test]
    fn debug_assert_evaluates_the_full_condition_and_resumes_at_the_next_statement() {
        use crate::{DebugAction, DebugLocation, DebugStop, Debugger, Host};

        #[derive(Default)]
        struct AssertDebugger {
            stops: Vec<(u32, String)>,
            jump_to: Option<u32>,
        }

        impl Host for AssertDebugger {
            fn debugger(&mut self) -> Option<&mut dyn Debugger> {
                Some(self)
            }
        }

        impl Debugger for AssertDebugger {
            fn has_breakpoint(&self, _: DebugLocation<'_>) -> bool {
                false
            }

            fn stopped(&mut self, stop: DebugStop<'_>) -> DebugAction {
                assert!(!stop.breakpoint);
                assert_eq!(stop.location.procedure, "run");
                self.stops
                    .push((stop.location.range.line, stop.locals[0].value.clone()));
                self.jump_to.take().map_or(DebugAction::Continue, |line| {
                    DebugAction::SetNextStatement { line }
                })
            }
        }

        let module = parse_module(
            r#"Sub Run()
    Dim count As Long
    Debug.Assert True
    Debug.Assert False And Mark(count)
    Debug.Print count
    Debug.Print "finished"
End Sub
Function Mark(ByRef count As Long) As Boolean
    count = count + 1
    Mark = True
End Function
"#,
        )
        .unwrap();
        let mut debugger = AssertDebugger::default();
        let result = module
            .load()
            .unwrap()
            .invoke_with_host("Run", &[], &mut debugger)
            .unwrap();
        assert_eq!(result.immediate_output, ["1", "finished"]);
        assert_eq!(debugger.stops, [(4, "1".into())]);

        let mut relocate = AssertDebugger {
            jump_to: Some(6),
            ..Default::default()
        };
        let result = module
            .load()
            .unwrap()
            .invoke_with_host("Run", &[], &mut relocate)
            .unwrap();
        assert_eq!(result.immediate_output, ["finished"]);
        assert_eq!(relocate.stops, [(4, "1".into()), (6, "1".into())]);

        let without_debugger = module.load().unwrap().invoke("Run", &[]).unwrap_err();
        assert_eq!(without_debugger.number, 18);
        assert_eq!(without_debugger.range.unwrap().line, 4);
        assert!(parse_module("Sub Run()\n    Debug.Assert\nEnd Sub").is_err());
    }

    #[test]
    fn debugger_breaks_on_changes_to_the_selected_scalar_in_its_original_frame() {
        use crate::{DebugAction, DebugLocalWatch, DebugLocation, DebugStop, Debugger, Host};

        #[derive(Default)]
        struct ScalarWatch {
            frame_id: Option<u64>,
            pauses: Vec<(String, u32, u64, bool)>,
        }

        impl Host for ScalarWatch {
            fn debugger(&mut self) -> Option<&mut dyn Debugger> {
                Some(self)
            }
        }

        impl Debugger for ScalarWatch {
            fn has_breakpoint(&self, location: DebugLocation<'_>) -> bool {
                matches!(
                    (location.procedure, location.range.line),
                    ("outer", 3) | ("main", 6)
                )
            }

            fn watched_local(&self) -> Option<DebugLocalWatch<'_>> {
                Some(DebugLocalWatch {
                    frame_id: self.frame_id?,
                    name: "value",
                })
            }

            fn stopped(&mut self, stop: DebugStop<'_>) -> DebugAction {
                let location = stop.location;
                self.pauses.push((
                    location.procedure.into(),
                    location.range.line,
                    location.frame_id,
                    stop.local_changed.is_some(),
                ));
                if location.procedure == "outer" {
                    assert!(!stop.watch_frame_alive);
                    assert!(stop.local_changed.is_none());
                    return DebugAction::Continue;
                }
                if self.frame_id.is_none() {
                    assert!(!stop.watch_frame_alive);
                    self.frame_id = Some(location.frame_id);
                    for local in stop.locals {
                        assert_eq!(local.watchable, local.name == "value");
                    }
                    assert!(stop.local_changed.is_none());
                } else {
                    assert!(stop.watch_frame_alive);
                    assert_eq!(stop.local_changed, self.watched_local());
                    if location.procedure == "main" {
                        return DebugAction::StepOver;
                    }
                }
                DebugAction::Continue
            }
        }

        let module = parse_module(
            r#"Sub Outer()
    Main
    Debug.Print "finished"
End Sub
Sub Main()
    Dim value As Long, values() As Long, receiver As New Collection
    value = 5
    Change value
    Debug.Print value
End Sub
Private Sub Change(ByRef original As Long)
    Dim value As Long
    value = 2
    original = original
    original = original + 1
    Debug.Print original
End Sub
"#,
        )
        .unwrap();
        let mut watch = ScalarWatch::default();
        let output = module
            .load()
            .unwrap()
            .invoke_with_host("Outer", &[], &mut watch)
            .unwrap();
        assert_eq!(output.immediate_output, ["6", "6", "finished"]);
        assert_eq!(
            watch.pauses,
            [
                ("main".into(), 6, 2, false),
                ("main".into(), 8, 2, true),
                ("change".into(), 16, 3, true),
                ("outer".into(), 3, 1, false),
            ]
        );
    }

    #[test]
    fn debugger_steps_through_live_call_frames_and_honors_breakpoints() {
        use crate::{DebugAction, DebugLocation, DebugStop, Debugger, Host};

        struct ScriptedDebugger {
            actions: std::collections::VecDeque<DebugAction>,
            visits: Vec<(String, u32, usize, bool)>,
        }

        impl Host for ScriptedDebugger {
            fn debugger(&mut self) -> Option<&mut dyn Debugger> {
                Some(self)
            }
        }

        impl Debugger for ScriptedDebugger {
            fn start_paused(&self) -> bool {
                true
            }

            fn has_breakpoint(&self, location: DebugLocation<'_>) -> bool {
                location.module == Some("probe") && location.range.line == 5
            }

            fn stopped(&mut self, stop: DebugStop<'_>) -> DebugAction {
                let location = stop.location;
                self.visits.push((
                    location.procedure.into(),
                    location.range.line,
                    location.depth,
                    stop.breakpoint,
                ));
                if location.procedure == "helper" {
                    assert_eq!(stop.locals[0].value, "7");
                    assert_eq!(stop.locals[0].name, "arg");
                }
                self.actions.pop_front().unwrap()
            }
        }

        let module = parse_module(
            r#"Sub Main()
    Helper 7
    Helper 8
    Debug.Print 9
    Debug.Print 10
End Sub
Private Sub Helper(ByVal arg As Long)
    Debug.Print arg
End Sub
"#,
        )
        .unwrap();
        let mut debugger = ScriptedDebugger {
            actions: [
                DebugAction::StepInto,
                DebugAction::StepOut,
                DebugAction::StepOver,
                DebugAction::Continue,
                DebugAction::Continue,
            ]
            .into(),
            visits: Vec::new(),
        };
        let mut session = module.load().unwrap();
        session.set_project_name("Probe");
        let output = session
            .invoke_with_host("Main", &[], &mut debugger)
            .unwrap();
        assert_eq!(output.immediate_output, ["7", "8", "9", "10"]);
        assert_eq!(
            debugger.visits,
            [
                ("main".into(), 2, 0, false),
                ("helper".into(), 8, 1, false),
                ("main".into(), 3, 0, false),
                ("main".into(), 4, 0, false),
                ("main".into(), 5, 0, true),
            ]
        );
        assert!(debugger.actions.is_empty());
    }

    #[test]
    fn debugger_inspects_owning_module_and_class_fields_without_running_getters() {
        use crate::{DebugAction, DebugLocation, DebugStop, Debugger};

        #[derive(Default)]
        struct Inspect {
            stops: usize,
        }
        impl Host for Inspect {
            fn debugger(&mut self) -> Option<&mut dyn Debugger> {
                Some(self)
            }
        }
        impl Debugger for Inspect {
            fn has_breakpoint(&self, _: DebugLocation<'_>) -> bool {
                false
            }
            fn stopped(&mut self, stop: DebugStop<'_>) -> DebugAction {
                self.stops += 1;
                if stop.location.module == Some("probe") {
                    assert_eq!(stop.evaluate_expression("count + Me.count").unwrap(), "15");
                    assert!(stop.evaluate_expression("Me.Dangerous").is_err());
                    assert!(stop.evaluate_expression("Me.count%").is_err());
                } else {
                    assert_eq!(stop.evaluate_expression("ranges(1) + count").unwrap(), "17");
                    assert!(stop.evaluate_expression("Me.count").is_err());
                }
                DebugAction::Continue
            }
        }

        let standard = parse_module(r#"
Private count As Long
Private ranges(1 To 2) As Integer
Sub Main()
    count = 9
    ranges(1) = 8
    Stop
    Dim item As New Probe
    item.Run
    Debug.Print count
End Sub
"#).unwrap();
        let class = parse_module(r#"
Private count As Long
Public Property Get Dangerous() As Long
    Debug.Print 99
    Dangerous = 4
End Property
Public Sub Run()
    Me.count = 12
    Dim count As Long
    count = 3
    Stop
    Debug.Print Me.count
End Sub
"#).unwrap();
        let mut host = Inspect::default();
        let result = standard.load_with_classes(&[("Probe", class)]).unwrap()
            .invoke_with_host("Main", &[], &mut host)
            .unwrap();
        assert_eq!(host.stops, 2);
        assert_eq!(result.immediate_output, ["12", "9"]);
    }

    #[test]
    fn debugger_inspects_paused_scalars_without_running_vba_or_changing_state() {
        use crate::{DebugAction, DebugLocation, DebugStop, Debugger};

        #[derive(Default)]
        struct Inspection {
            stops: usize,
        }

        impl Host for Inspection {
            fn debugger(&mut self) -> Option<&mut dyn Debugger> {
                Some(self)
            }

            fn comparison_locale(&self) -> Option<&str> {
                Some("en-US")
            }
        }

        impl Debugger for Inspection {
            fn has_breakpoint(&self, location: DebugLocation<'_>) -> bool {
                location.procedure == "probe" && location.range.line == 11
            }

            fn stopped(&mut self, stop: DebugStop<'_>) -> DebugAction {
                self.stops += 1;
                for (source, expected) in [
                    ("? Amount + 1", "32768"),
                    ("label = \"ö\"", "True"),
                    ("label & \"!\"", "\"Ö!\""),
                    ("amount = 0", "False"),
                    ("amount", "32767"),
                    ("values(0)", "0"),
                ] {
                    assert_eq!(stop.evaluate_expression(source).unwrap(), expected);
                }
                for unsupported in [
                    "Danger()",
                    "target.Count",
                    "target",
                    "values(-1)",
                    "values",
                    "Let amount = 0",
                    "amount: Danger",
                    "count",
                ] {
                    assert!(
                        stop.evaluate_expression(unsupported).is_err(),
                        "{unsupported}"
                    );
                }
                assert!(stop.evaluate_expression(&" ".repeat(4097)).is_err());
                assert!(
                    stop.evaluate_expression("1 / 0")
                        .unwrap_err()
                        .contains("11")
                );
                DebugAction::Continue
            }
        }

        let program = parse_module(
            r#"Option Compare Text
Dim hits As Long
Sub Main()
    Dim count As Integer
    count = 32767
    Probe count, "Ö"
    Debug.Print count, hits
End Sub
Private Sub Probe(ByRef amount As Variant, ByVal label As String)
    Dim target As New Collection, values(0) As Long
    amount = amount - 1
    Debug.Print amount, label
End Sub
Private Function Danger() As Long
    hits = hits + 1
    Danger = hits
End Function
"#,
        )
        .unwrap();
        let mut inspection = Inspection::default();
        let result = program
            .load()
            .unwrap()
            .invoke_with_host("Main", &[], &mut inspection)
            .unwrap();
        assert_eq!(inspection.stops, 1);
        assert_eq!(result.immediate_output, ["32766\tÖ", "32766\t0"]);
    }

    #[test]
    fn debugger_relocates_across_branches_and_rejects_unavailable_lines() {
        use crate::{DebugAction, DebugLocation, DebugStop, Debugger, Host};

        struct ScriptedDebugger {
            actions: std::collections::VecDeque<DebugAction>,
            stops: Vec<(u32, Option<u32>)>,
        }

        impl Host for ScriptedDebugger {
            fn debugger(&mut self) -> Option<&mut dyn Debugger> {
                Some(self)
            }
        }

        impl Debugger for ScriptedDebugger {
            fn start_paused(&self) -> bool {
                true
            }

            fn has_breakpoint(&self, _: DebugLocation<'_>) -> bool {
                false
            }

            fn stopped(&mut self, stop: DebugStop<'_>) -> DebugAction {
                self.stops
                    .push((stop.location.range.line, stop.rejected_line));
                self.actions.pop_front().unwrap()
            }
        }

        let module = parse_module(
            r#"Sub Run()
    Debug.Print "outer"
    For index = 1 To 1
        Debug.Print "loop"
    Next
    If False Then
        Debug.Print "first arm"
    Else
        Debug.Print "second arm"
    End If
    Debug.Print "tail"
End Sub
Sub Unrelated()
    Debug.Print "unrelated"
End Sub
"#,
        )
        .unwrap();
        let mut debugger = ScriptedDebugger {
            actions: [
                DebugAction::SetNextStatement { line: 14 },
                DebugAction::SetNextStatement { line: 4 },
                DebugAction::SetNextStatement { line: 7 },
                DebugAction::SetNextStatement { line: 9 },
                DebugAction::StepInto,
                DebugAction::SetNextStatement { line: 3 },
                DebugAction::StepInto,
                DebugAction::SetNextStatement { line: 11 },
                DebugAction::SetNextStatement { line: 4 },
                DebugAction::StepInto,
                DebugAction::SetNextStatement { line: 11 },
                DebugAction::Continue,
            ]
            .into(),
            stops: Vec::new(),
        };
        let result = module
            .load()
            .unwrap()
            .invoke_with_host("Run", &[], &mut debugger)
            .unwrap();
        assert_eq!(result.immediate_output, ["second arm", "loop", "tail"]);
        assert_eq!(
            debugger.stops,
            [
                (2, None),
                (2, Some(14)),
                (2, Some(4)),
                (7, None),
                (9, None),
                (11, None),
                (3, None),
                (4, None),
                (11, None),
                (4, None),
                (6, None),
                (11, None),
            ]
        );
        assert!(debugger.actions.is_empty());
    }

    #[test]
    fn end_clears_project_variables_and_skips_class_termination() {
        use crate::Host;

        struct Lifecycle(usize);
        impl Host for Lifecycle {
            fn end_project(&mut self) {
                self.0 += 1;
            }
        }

        let main = parse_module(
            r#"
Private pending As Widget
Private total As Long
Sub Main()
    total = 9
    Debug.Print NextValue()
    Set pending = New Widget
    Set pending.Link = pending
    Other.SetCount
    On Error Resume Next
    If total = 9 Then End
    Debug.Print "unreachable"
End Sub
Sub Check()
    Debug.Print total, NextValue(), Other.Stored, pending Is Nothing
End Sub
Private Function NextValue() As Long
    Static previous As Long
    NextValue = previous
    previous = previous + 1
End Function
"#,
        )
        .unwrap();
        let class = parse_module(
            r#"Public Link As Widget
Private Sub Class_Terminate()
Debug.Print "unexpected termination"
End Sub"#,
        )
        .unwrap();
        let other = parse_module(
            "Public Stored As Long
Sub SetCount()
Stored = 7
End Sub",
        )
        .unwrap();
        let mut main = main.load_with_classes(&[("Widget", class)]).unwrap();
        let mut modules =
            std::collections::BTreeMap::from([("other".into(), other.load().unwrap())]);
        let mut host = Lifecycle(0);
        let stopped = main
            .invoke_with_project("Main", &[], &mut modules, &mut host)
            .unwrap();
        assert!(stopped.ended);
        assert_eq!(stopped.immediate_output, ["0"]);
        assert_eq!(host.0, 1);
        let reset = main
            .invoke_with_project("Check", &[], &mut modules, &mut host)
            .unwrap();
        assert!(!reset.ended);
        assert_eq!(reset.immediate_output, ["0\t0\t0\tTrue"]);
    }

    #[test]
    fn predeclared_class_instances_are_lazy_and_shared_by_the_project() {
        let class = parse_module(
            r#"
Attribute VB_Name = "Counter"
Attribute VB_PredeclaredId = True
Public Hits As Long
Private Sub Class_Initialize()
    Hits = 10
    Debug.Print "initialized"
End Sub
"#,
        )
        .unwrap();
        let mut main = parse_module(
            r#"
Option Explicit
Sub Bump()
    Other.Bump
    Debug.Print Counter.Hits, Counter Is Counter
End Sub
Sub Independent()
    Dim otherCounter As Counter
    Set otherCounter = New Counter
    Debug.Print Counter.Hits, otherCounter.Hits, Counter Is otherCounter
End Sub
Sub Shadowed()
    Dim Counter As Long
    Counter = 17
    Debug.Print Counter
End Sub
Sub InvalidSet()
    Set Counter = Nothing
End Sub
Sub ResetProject()
    End
End Sub
"#,
        )
        .unwrap()
        .load_with_classes(&[("Counter", class)])
        .unwrap();
        let other = parse_module(
            "Option Explicit\nPublic Sub Bump()\nCounter.Hits = Counter.Hits + 1\nEnd Sub",
        )
        .unwrap()
        .load()
        .unwrap();
        let mut modules = std::collections::BTreeMap::from([("other".into(), other)]);
        let mut invoke =
            |name| main.invoke_with_project(name, &[], &mut modules, &mut crate::host::NoHost);
        assert_eq!(invoke("Shadowed").unwrap().immediate_output, ["17"]);
        assert_eq!(
            invoke("Bump").unwrap().immediate_output,
            ["initialized", "11\tTrue"]
        );
        assert_eq!(invoke("Bump").unwrap().immediate_output, ["12\tTrue"]);
        assert_eq!(
            invoke("Independent").unwrap().immediate_output,
            ["initialized", "12\t10\tFalse"]
        );
        assert!(invoke("InvalidSet").is_err());
        assert_eq!(invoke("Bump").unwrap().immediate_output, ["13\tTrue"]);
        assert!(invoke("ResetProject").unwrap().ended);
        assert_eq!(
            invoke("Bump").unwrap().immediate_output,
            ["initialized", "11\tTrue"]
        );
    }

    #[test]
    fn stop_pauses_only_once_and_resumes_with_module_state() {
        use crate::{DebugAction, DebugLocation, DebugStop, Debugger, Host};

        struct Pauses(Vec<u32>);
        impl Host for Pauses {
            fn debugger(&mut self) -> Option<&mut dyn Debugger> {
                Some(self)
            }
        }
        impl Debugger for Pauses {
            fn has_breakpoint(&self, _: DebugLocation<'_>) -> bool {
                false
            }

            fn stopped(&mut self, stop: DebugStop<'_>) -> DebugAction {
                self.0.push(stop.location.range.line);
                DebugAction::Continue
            }
        }
        let module = parse_module(
            r#"
Private count As Long
Sub Main()
    count = count + 1
    Stop: Debug.Print count
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        let mut host = Pauses(Vec::new());
        for number in ["1", "2"] {
            let result = session.invoke_with_host("Main", &[], &mut host).unwrap();
            assert!(!result.ended);
            assert_eq!(result.immediate_output, [number]);
        }
        assert_eq!(host.0, [5, 5]);
    }

    #[test]
    fn debugger_stop_cannot_be_swallowed_by_error_handlers() {
        use crate::{DebugAction, DebugLocation, DebugStop, Debugger, Host};

        struct StopAtHelper {
            writes: usize,
        }

        impl Host for StopAtHelper {
            fn debugger(&mut self) -> Option<&mut dyn Debugger> {
                Some(self)
            }

            fn global(
                &mut self,
                name: &str,
                _: &[Value],
            ) -> Result<Option<Value>, crate::HostError> {
                assert_eq!(name, "writesomething");
                self.writes += 1;
                Ok(Some(Value::Empty))
            }
        }

        impl Debugger for StopAtHelper {
            fn has_breakpoint(&self, location: DebugLocation<'_>) -> bool {
                location.procedure == "helper"
            }

            fn stopped(&mut self, _: DebugStop<'_>) -> DebugAction {
                DebugAction::Stop
            }
        }

        let module = parse_module(
            "Sub Main()\nOn Error Resume Next\nHelper\nWriteSomething\nEnd Sub\nSub Helper()\nWriteSomething\nEnd Sub",
        ).unwrap();
        let mut host = StopAtHelper { writes: 0 };
        let error = module
            .load()
            .unwrap()
            .invoke_with_host("Main", &[], &mut host)
            .unwrap_err();
        assert_eq!(error.number, 18);
        assert_eq!(error.range.unwrap().line, 7);
        assert_eq!(host.writes, 0);
    }

    #[test]
    fn tracing_reads_local_values_without_changing_byref_bindings() {
        let module = parse_module(
            r#"
Sub Run()
    Dim values(1) As Long
    values(1) = 42
    Update values(1), "line" & Chr(10) & String$(100, "x")
    Debug.Print values(1)
End Sub
Private Sub Update(ByRef count As Long, ByVal note As String)
    count = count + 1
End Sub
"#,
        )
        .unwrap();
        let mut session = module.load().unwrap();
        session.set_tracing(true);
        assert_eq!(session.invoke("Run", &[]).unwrap().immediate_output, ["43"]);
        let trace = session.execution_trace().unwrap();
        let before = trace
            .events
            .iter()
            .find(|event| {
                event.procedure.as_ref() == "update" && event.kind == crate::TraceKind::Statement
            })
            .unwrap();
        assert_eq!(before.locals[0].name, "count");
        assert_eq!(before.locals[0].value, "42");
        assert_eq!(before.locals[1].name, "note");
        assert!(before.locals[1].value.starts_with("\"line\\nx"));
        assert!(before.locals[1].value.ends_with("…\""));
    }

    #[test]
    fn tracing_keeps_a_bounded_prefix_when_execution_fails() {
        let module = parse_module(
            "Sub Probe()
Dim i As Long
For i = 1 To 2000
 i = i
Next
Debug.Print 1 / 0
End Sub",
        )
        .unwrap();
        let mut session = module.load().unwrap();
        session.set_tracing(true);
        let error = session.invoke("Probe", &[]).unwrap_err();
        assert_eq!(error.number, 11);
        let trace = session.execution_trace().unwrap();
        assert_eq!(trace.events.len(), 1024);
        assert!(trace.truncated);
    }
}

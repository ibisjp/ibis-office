Attribute VB_Name = "FixedPointProbe"
Option Explicit

Private operandCalls As Long

Public Sub FixedPointParity()
    Dim cash As Currency
    Dim dec As Variant
    cash = CCur(1.25)
    dec = CDec(2)
    Debug.Print TypeName(cash + dec), cash + dec, TypeName(cash * dec), cash * dec
    Debug.Print TypeName(dec / cash), dec / cash, TypeName(cash / dec), cash / dec
    Debug.Print TypeName(dec / 4), dec / 4, TypeName(dec / 4#), dec / 4#
    Debug.Print TypeName(dec / CSng(4)), TypeName(dec / "4")
    Debug.Print TypeName(cash * 2#), TypeName(cash + 2#)
    On Error Resume Next
    Debug.Print 0 / 0
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CDbl(0) / Empty
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CDec(0) / 0
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CDec(0) / CCur(0)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print TypeName(0 ^ 0), 0 ^ 0, 2 ^ 3 ^ 2, -2 ^ 2, (-2) ^ 2
    Debug.Print 0 ^ -1
    Debug.Print Err.Number
    Err.Clear
    Debug.Print CCur(0) ^ CDec(-0.5)
    Debug.Print Err.Number
End Sub

Private Function ZeroOperand() As Double
    operandCalls = operandCalls + 1
    ZeroOperand = 0
End Function

Public Sub FloatingAssignmentParity()
    Dim result As Double, invalid As Double, keep As Double, v As Variant
    Dim zero As Double
    operandCalls = 0
    On Error Resume Next
    Let result = (1# / ZeroOperand())
    Debug.Print Err.Number, operandCalls, result > 1E300
    Err.Clear
    invalid = result * zero
    Debug.Print Err.Number
    Err.Clear
    Debug.Print invalid = invalid
    Debug.Print Err.Number
    Err.Clear
    keep = 7
    v = 1#
    keep = v / zero
    Debug.Print Err.Number, keep
    Err.Clear
    invalid = CDbl(0) / zero
    Debug.Print Err.Number
    Err.Clear
    Debug.Print invalid > zero
    Debug.Print Err.Number
    Err.Clear
    result = (CDbl(1) + 0) / (-zero)
    Debug.Print Err.Number, result < -1E300
    Err.Clear
    result = (CSng(1) + CLng(1)) / zero
    Debug.Print Err.Number, result > 1E300
    Err.Clear
    result = (CCur(1) * 2#) / zero
    Debug.Print Err.Number, result > 1E300
    Err.Clear
    keep = (CVar(2#) + 1) / zero
    Debug.Print Err.Number, keep
End Sub

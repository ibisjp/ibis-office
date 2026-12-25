Attribute VB_Name = "FixedPointNativeConversions"
Option Explicit

Public Sub CaptureFixedPointConversions(Optional ByVal writeCells As Boolean = False)
    Dim items As Variant, index As Long
    items = Array( _
        "2147483647.499999999999", "0.5000000000000000000000000001", _
        "2147483647.500000000001", "2147483647.5", _
        "-2147483648.5", "-2147483648.500000000001", _
        "-0.5000000000000000000000000001", "0.4999999999999999999999999999", _
        "0.5", "1.5", "2.5", "2147483647.4999", _
        "2147483647", "2147483647.0001", _
        "-2147483648", "-2147483648.0001", _
        "2147483646.5", "-2147483647.5")
    For index = LBound(items) To UBound(items)
        CaptureFixedPointConversion CStr(items(index)), index + 1, writeCells
    Next
End Sub

Private Sub CaptureFixedPointConversion(ByVal inputText As String, ByVal rowNumber As Long, ByVal writeCells As Boolean)
    Dim decimalValue As Variant, longValue As Long
    Dim stage As String, resultType As String, decimalText As String, number As Long
    Dim result As String

    On Error GoTo Failed
    stage = "CDec"
    decimalValue = CDec(inputText)
    resultType = TypeName(decimalValue)
    stage = "CStr"
    decimalText = CStr(decimalValue)
    stage = "CLng"
    longValue = CLng(decimalValue)
    stage = "OK"
    GoTo Record

Failed:
    number = Err.Number
    Resume Record

Record:
    On Error GoTo 0
    result = inputText & "|" & resultType & "|" & stage & "|" & CStr(longValue) & "|" & CStr(number)
    If writeCells Then
        Cells(rowNumber, 1).Value2 = result
        Cells(rowNumber, 2).Value2 = "[" & decimalText & "]"
        ThisWorkbook.Save
    Else
        Debug.Print result
    End If
End Sub

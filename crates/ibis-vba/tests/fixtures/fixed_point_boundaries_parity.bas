Attribute VB_Name = "FixedPointBoundaries"
Option Explicit

Public Sub FixedPointBoundaryProbe(Optional ByVal writeCells As Boolean = False)
    Dim cash As Currency, exact As Variant, negativeDate As Date
    Dim attempt As Long, failure As Long
    cash = CCur(1.25)
    exact = CDec(2)
    negativeDate = CDate(-1.75)

    RecordFixedPoint writeCells, 1, "sum", cash + exact
    RecordFixedPoint writeCells, 2, "product", cash * exact
    RecordFixedPoint writeCells, 3, "decimal divide", exact / cash
    RecordFixedPoint writeCells, 4, "currency divide", cash / exact
    RecordFixedPoint writeCells, 5, "currency double", cash + 2#
    RecordFixedPoint writeCells, 6, "round currency even", CInt(CCur(2.5))
    RecordFixedPoint writeCells, 7, "round decimal even", CLng(CDec(2.5))
    RecordFixedPoint writeCells, 8, "round decimal odd", CLng(CDec(-3.5))
    RecordFixedPoint writeCells, 9, "decimal integer division", CCur(5) \ CDec(2.5)
    RecordFixedPoint writeCells, 10, "decimal modulus", CDec(10.5) Mod CCur(3)
    RecordFixedPoint writeCells, 11, "negative date addition", CDbl(negativeDate + 0.25)
    RecordFixedPoint writeCells, 12, "negative date difference", negativeDate - CDate(-1.25)
    RecordFixedPoint writeCells, 13, "date chronology", CInt(negativeDate > CDate(-1.25))
    RecordFixedPoint writeCells, 14, "date fractions", CInt(CDate(-0.25) = CDate(0.25))
    RecordFixedPoint writeCells, 15, "date add crossing epoch", CDbl(DateAdd("h", 6, negativeDate))
    RecordLongConversion writeCells, 16, "decimal long boundary", "2147483647.499999999999"
    RecordLongConversion writeCells, 17, "above exact half", "0.5000000000000000000000000001"

    On Error Resume Next
    Err.Clear
    attempt = CLng(CDec("2147483647.500000000001"))
    failure = Err.Number
    On Error GoTo 0
    RecordFixedPoint writeCells, 18, "long overflow error", failure

    On Error Resume Next
    Err.Clear
    attempt = CCur(1) \ CDec(0.5)
    failure = Err.Number
    On Error GoTo 0
    RecordFixedPoint writeCells, 19, "rounded zero divisor", failure
End Sub

Private Sub RecordLongConversion(ByVal writeCells As Boolean, ByVal recordRow As Long, ByVal label As String, ByVal inputText As String)
    Dim value As Variant, failure As Long
    On Error Resume Next
    Err.Clear
    value = CLng(CDec(inputText))
    failure = Err.Number
    On Error GoTo 0
    If failure = 0 Then
        RecordFixedPoint writeCells, recordRow, label, value
    Else
        RecordFixedPoint writeCells, recordRow, label & " (error)", failure
    End If
End Sub

Private Sub RecordFixedPoint(ByVal writeCells As Boolean, ByVal recordRow As Long, ByVal label As String, ByVal value As Variant)
    Dim result As String, numberText As String
    numberText = LTrim$(Str$(value))
    If Left$(numberText, 1) = "." Then numberText = "0" & numberText
    If Left$(numberText, 2) = "-." Then numberText = "-0" & Mid$(numberText, 2)
    result = label & "|" & TypeName(value) & "|" & numberText
    If writeCells Then
        Cells(recordRow, 1).Value2 = result
        ThisWorkbook.Save
    Else
        Debug.Print result
    End If
End Sub

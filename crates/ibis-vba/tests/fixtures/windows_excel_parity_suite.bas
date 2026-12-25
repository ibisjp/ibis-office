Attribute VB_Name = "ExcelParitySuite"
Option Explicit

Private scalarValue As Long
Private factoryTrace As String
Private activeEventCase As String
Private Const CaptureBase As Long = 20

Private Enum CaptureMode
    CaptureThree = 3
End Enum

Public Function ParityEventCase() As String
    ParityEventCase = activeEventCase
End Function

Public Sub CaptureExcelEventParity()
    RunExcelParity "calculation"
    Range("J1").Value2 = Range("B1").Value2
    Range("J2").Value2 = Range("D1").Value2
    RunExcelParity "selection"
    Range("J3").Value2 = Range("A1").Value2
    Range("J4").Value2 = Range("A2").Value2
    Range("J5").Value2 = Range("A3").Value2
End Sub

Public Sub CaptureExcelLanguageParity()
    Dim values() As Long, fixed As String * 4, issue As Variant
    values = MakeNumberArray()
    Range("N1").Value2 = VarType(values)
    Range("N2").Value2 = LBound(values)
    Range("N3").Value2 = UBound(values)
    Range("N4").Value2 = values(2)
    Range("N5").Value2 = CountCaptureArguments()
    Range("N6").Value2 = CountCaptureArguments(12, "x", False)
    Range("N7").Value2 = CaptureBase + CaptureThree
    fixed = "AB"
    Mid$(fixed, 2, 1) = "Z"
    Range("N8").Value2 = "[" & fixed & "]"
    Range("N9").Value2 = NextCaptureCounter()
    Range("N10").Value2 = NextCaptureCounter()
    issue = CVErr(2042)
    Range("N11").Value2 = VarType(issue)
    Range("N12").Value2 = IsError(issue)
    Range("N13").Value2 = CLng(issue)
    Range("N14").Value2 = True Eqv False
    Range("N15").Value2 = Left$("Excel", 3)
    Range("N16").Value2 = IIf(False, "first", "second")
    Range("N17").Value2 = CDbl(TimeSerial(36, 0, 0))
    On 2 GoSub firstBranch, secondBranch
    On 1 GoTo finished, firstBranch
    Exit Sub
firstBranch:
    Range("N18").Value2 = 1
    Return
secondBranch:
    Range("N18").Value2 = 2
    Return
finished:
    Range("N19").Value2 = "finished"
End Sub

Private Function CountCaptureArguments(ParamArray values() As Variant) As Long
    CountCaptureArguments = UBound(values) - LBound(values) + 1
End Function

Private Function NextCaptureCounter() As Long
    Static count As Long
    count = count + 1
    NextCaptureCounter = count
End Function

Public Sub CaptureExcelCellParity()
    RunExcelParity "legacy-array-formulas"
    Range("L1:L7").Value2 = Range("B1:B7").Value2
    RunExcelParity "format-pictures"
    Range("M1:M7").Value2 = Range("B1:B7").Value2
End Sub

' Import the companion .bas modules into a disposable workbook.
' Call one case at a time from the Immediate window.
Public Sub RunExcelParity(ByVal caseName As String)
    On Error GoTo ProbeFailed
    Debug.Print "begin", caseName
    Select Case LCase$(caseName)
        Case "collection"
            CollectionParityProbe.CollectionParity
        Case "language"
            LanguageParityProbe.LanguageParity
        Case "error-line"
            ErrorLineProbe.ErrorLineParity
        Case "byref"
            ByRefArrayElementProbe.ArrayElementRefs
        Case "scalar-byval-and-week"
            ProbeScalarAndWeek
        Case "factory-indexing"
            ProbeFactoryResults
        Case "arrays"
            WorksheetArrayParityProbe.WorksheetArrayParity
        Case "legacy-array-formulas"
            FormulaArrayParityProbe.ProbeFormulaArray
            PrintCellProbeResults
        Case "format-pictures"
            FormatPictureParityProbe.ProbeFormatPictures
            PrintCellProbeResults
        Case "value-text"
            WorksheetValueTextProbe.VerifyVbaValueStrings
        Case "array-value-text"
            WorksheetValueTextProbe.VerifyVbaArrayValueStrings
        Case "dates"
            WorksheetDatesParityProbe.WorksheetDatesParity
        Case "fixed-point"
            FixedPointProbe.FixedPointParity
        Case "loop-precision"
            ProbePreciseLoops
        Case "floating-assignment"
            FixedPointProbe.FloatingAssignmentParity
        Case "finance"
            FinancialParityProbe.FinancialParity
        Case "finance-errors"
            FinancialParityProbe.FinancialEdges
        Case "hijri"
            HijriParityProbe.HijriParity
        Case "range"
            WorksheetRangeParityProbe.WorksheetRangeParity
        Case "range-end"
            WorksheetRangeParityProbe.WorksheetRangeEndParity
        Case "range-sort"
            WorksheetRangeParityProbe.WorksheetRangeSortParity
        Case "union"
            WorksheetUnionParityProbe.WorksheetUnionParity
            Debug.Print Range("A2").Value2, Range("B2").Value2, Range("C2").Value2, Range("D2").Value2
        Case "find"
            WorksheetFindParityProbe.WorksheetFindParity
        Case "find-width"
            WorksheetFindParityProbe.WorksheetFindWidthParity
        Case "selection"
            activeEventCase = "selection"
            ProbeSelection
        Case "worksheet-structure"
            WorksheetStructureProbe.WorksheetStructureParity
        Case "range-calculation"
            WorksheetCalculateRangeProbe.WorksheetCalculateRangeParity
        Case "calculation"
            activeEventCase = "calculation"
            WorksheetEventsParityProbe.PrepareCalculationParity
            WorksheetEventsParityProbe.WorksheetCalculationParity
        Case Else
            Err.Raise 5, "ExcelParitySuite", "Unknown comparison case: " & caseName
    End Select
    activeEventCase = ""
    Debug.Print "end", caseName
    Exit Sub
ProbeFailed:
    activeEventCase = ""
    Err.Raise Err.Number, Err.Source, Err.Description
End Sub

Private Sub PrintCellProbeResults()
    Dim rowIndex As Long
    For rowIndex = 1 To 7
        Debug.Print Cells(rowIndex, 1).Value2, Cells(rowIndex, 2).Value2
    Next rowIndex
End Sub

Private Sub ProbePreciseLoops()
    Dim amount As Currency, visits As Long
    For amount = 900000000000000@ To 900000000000000.0001@ Step 0.0001@
        visits = visits + 1
        If visits > 4 Then Exit For
    Next amount
    Debug.Print "currency", visits, amount > 900000000000000.0001@
#If Win64 Then
    Dim counter As LongLong
    visits = 0
    For counter = CLngLng("9007199254740992") To CLngLng("9007199254740993")
        visits = visits + 1
        If visits > 4 Then Exit For
    Next counter
    Debug.Print "longlong", visits, counter = CLngLng("9007199254740994")
#End If
End Sub

Private Sub ProbeScalarAndWeek()
    scalarValue = 7
    PrintScalar scalarValue, ChangeScalar()
    scalarValue = 8
    PrintScalar copy:=scalarValue, later:=ChangeScalar()
    scalarValue = 9
    PrintScalar later:=ChangeScalar(), copy:=scalarValue
    scalarValue = 10
    PrintScalarRef target:=scalarValue, later:=ChangeScalar()
    Debug.Print scalarValue

    Dim d As Date, offset As Long
    For offset = 0 To 4
        d = DateAdd("d", offset, #12/28/2003#)
        Debug.Print DatePart("ww", d, vbMonday, vbFirstFourDays), Format$(d, "ww", vbMonday, vbFirstFourDays)
    Next offset
    Debug.Print DatePart("ww", #12/29/1851#, vbMonday, vbFirstFourDays), DatePart("ww", #12/29/1856#, vbMonday, vbFirstFourDays)
End Sub

Private Sub PrintScalar(ByVal copy As Long, ByVal later As Long)
    Debug.Print copy, later, scalarValue
End Sub

Private Sub PrintScalarRef(ByRef target As Long, ByVal later As Long)
    PrintScalar target, later
    target = target + 1
End Sub

Private Function ChangeScalar() As Long
    scalarValue = 42
    ChangeScalar = 99
End Function

Private Sub ProbeSelection()
    Dim previousEvents As Boolean
    previousEvents = Application.EnableEvents
    On Error GoTo RestoreEvents
    Application.EnableEvents = False
    Range("A10").Select
    Range("A1:A3").ClearContents
    Application.EnableEvents = True
    Union(Range("B3"), Range("D5")).Select
    Debug.Print "selection", Range("A1").Value2, Range("A2").Value2, Range("A3").Value2
    Range("F8").Select
    Debug.Print "selection-single", Range("A1").Value2, Application.EnableEvents
    Range("F9").Select
    Debug.Print "selection-suppressed", Range("A1").Value2
RestoreEvents:
    Application.EnableEvents = previousEvents
    If Err.Number <> 0 Then Debug.Print "event error", Err.Number, Err.Description
End Sub

Private Sub ProbeFactoryResults()
    Dim result As Variant
    factoryTrace = ""
    Debug.Print MakeNumberArray(ReadFactoryIndex()), factoryTrace, VarType(MakeNumberArray(1))
    result = MakeProbeCollection("answer") + 1
    Debug.Print result, VarType(result)
    On Error Resume Next
    Err.Clear
    result = MakeNumberArray(3)
    Debug.Print Err.Number
    Err.Clear
    On Error GoTo 0
End Sub

Private Function MakeNumberArray() As Long()
    Dim data(1 To 2) As Long
    factoryTrace = factoryTrace & "A"
    data(1) = 12
    data(2) = 57
    MakeNumberArray = data
End Function

Private Function ReadFactoryIndex() As Long
    factoryTrace = factoryTrace & "I"
    ReadFactoryIndex = 2
End Function

Private Function MakeProbeCollection() As Collection
    Dim entries As New Collection
    entries.Add 32767%, "answer"
    Set MakeProbeCollection = entries
End Function

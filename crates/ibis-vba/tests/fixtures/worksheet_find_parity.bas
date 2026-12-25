Attribute VB_Name = "WorksheetFindParityProbe"
Option Explicit

Public Sub WorksheetFindParity()
    Dim area As Range, hit As Range
    Range("A1").Value2 = "alpha"
    Range("B1").Value2 = "Alpha"
    Range("A2").Value2 = "Alpha"
    Range("B2").Formula = "=""Alpha"""
    Range("C2").Value2 = "star*"
    Set area = Range("A1:C2")

    Set hit = area.Find(What:="Alpha", LookIn:=xlValues, LookAt:=xlWhole, SearchOrder:=xlByRows, MatchCase:=True)
    Debug.Print "first", hit.Address
    Set hit = area.FindNext(After:=hit)
    Debug.Print "next", hit.Address
    Set hit = area.FindPrevious(After:=hit)
    Debug.Print "previous", hit.Address

    Set hit = area.Find("Alpha", LookIn:=xlFormulas, SearchOrder:=xlByColumns, MatchCase:=True)
    Debug.Print "columns", hit.Address
    Set hit = area.Find("Alpha", After:=Range("A2"), MatchCase:=True)
    Debug.Print "saved", hit.Address
    Set hit = area.Find("star~*", LookAt:=xlWhole, SearchDirection:=xlPrevious)
    Debug.Print "escaped", hit.Address
    Set hit = area.Find("=""Al?ha""", LookIn:=xlFormulas, LookAt:=xlWhole)
    Debug.Print "formula", hit.Address
    Set hit = area.Find("no such cell")
    Debug.Print "missing", hit Is Nothing
End Sub

Public Sub WorksheetFindWidthParity()
    Dim area As Range, hit As Range
    Range("D1") = "A"
    Range("D2") = ChrW(&HFF21&)
    Set area = Range("D1:D2")
    Set hit = area.Find("A", After:=Range("D1"), LookIn:=xlValues, LookAt:=xlWhole, MatchByte:=True)
    Debug.Print "match-width", hit.Address
    Set hit = area.Find("A", After:=Range("D1"))
    Debug.Print "saved-width", hit.Address
    Set hit = area.Find("A", After:=Range("D1"), MatchByte:=False)
    Debug.Print "ignore-width", hit.Address
    Set hit = area.FindNext(After:=hit)
    Debug.Print "continue-width", hit.Address

    Range("D3") = ChrW(&HFF76&) & ChrW(&HFF9E&)
    Set hit = Range("D3").Find(ChrW(&H30AC&), LookIn:=xlValues, LookAt:=xlWhole, MatchByte:=False)
    Debug.Print "voiced-kana", hit.Address

    Range("D4") = ChrW(&HFF0A&)
    Range("D5") = "other"
    Set hit = Range("D4:D5").Find(ChrW(&HFF0A&), After:=Range("D4"), LookIn:=xlValues, LookAt:=xlWhole)
    Debug.Print "fullwidth-literal", hit.Address

    Range("D6") = ChrW(&H2460&)
    Set hit = Range("D6").Find("1", LookIn:=xlValues, LookAt:=xlWhole, MatchByte:=False)
    Debug.Print "circled-number", hit Is Nothing
End Sub

Public Sub ProbeFindAreas()
    Dim scope As Range, found As Range
    Set scope = Union(Range("A1:A2"), Range("D1:D2"))
    Range("A1:A2").Value2 = "match"
    Range("D1:D2").Value2 = "match"
    On Error Resume Next
    Set found = scope.Find("match", LookIn:=xlValues, LookAt:=xlWhole, SearchOrder:=xlByRows)
    Range("A10").Value2 = FindProbeResult(found, Err.Number)
    Set found = Nothing
    Err.Clear
    Set found = scope.FindNext(After:=Range("A2"))
    Range("A11").Value2 = FindProbeResult(found, Err.Number)
    Set found = Nothing
    Err.Clear
    Set found = scope.FindPrevious(After:=Range("D1"))
    Range("A12").Value2 = FindProbeResult(found, Err.Number)
    Set found = Nothing
    Err.Clear
    Set found = scope.Find("match", After:=Range("B1"), LookIn:=xlValues)
    Range("A13").Value2 = FindProbeResult(found, Err.Number)
    Set found = Nothing
    Err.Clear
    Set found = Union(Range("D1:D2"), Range("A1:A2")).Find("match", LookIn:=xlValues, SearchOrder:=xlByColumns)
    Range("A14").Value2 = FindProbeResult(found, Err.Number)
    Set found = Nothing
    Err.Clear
    Range("D2").Value2 = "second"
    Set found = scope.Find("second", LookIn:=xlValues, LookAt:=xlWhole)
    Range("A15").Value2 = FindProbeResult(found, Err.Number)
    On Error GoTo 0
End Sub

Private Function FindProbeResult(ByVal found As Range, ByVal fault As Long) As String
    If fault <> 0 Then
        FindProbeResult = CStr(fault)
    ElseIf found Is Nothing Then
        FindProbeResult = "nothing"
    Else
        FindProbeResult = found.Address
    End If
End Function

Public Sub ProbeOverlappingFind()
    Dim scope As Range, afterCell As Range, hit As Range, i As Long
    Range("A1:C3").Value2 = "needle"
    Set scope = Union(Range("A1:B2"), Range("B2:C3"))
    Range("E1").Value2 = scope.Address
    For i = 1 To 6
        Set afterCell = Range(Choose(i, "A1", "A2", "B1", "B2", "C2", "C3"))
        Set hit = scope.Find("needle", After:=afterCell, LookIn:=xlValues, LookAt:=xlWhole, SearchOrder:=xlByRows)
        Cells(i + 1, 5).Value2 = hit.Address
        Set hit = scope.FindPrevious(After:=afterCell)
        Cells(i + 1, 6).Value2 = hit.Address
        Set hit = scope.Find("needle", After:=afterCell, SearchOrder:=xlByColumns)
        Cells(i + 1, 7).Value2 = hit.Address
    Next i
End Sub

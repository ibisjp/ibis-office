Attribute VB_Name = "WorksheetFormatSearchProbe"
Option Explicit

' Run only in a disposable workbook. The probe uses cells A1:F8.
Public Sub WorksheetFormatSearchParity()
    Dim result As Range
    Dim replaced As Boolean

    Range("A1:A4").Clear
    Range("A1:A3").Value2 = "alpha"
    Range("A2:A3").Font.Bold = True
    Range("A3:A4").NumberFormat = "0.00"
    Range("A4").Font.Bold = True

    Application.FindFormat.Clear
    Application.FindFormat.Font.Bold = True
    Set result = Range("A1:A4").Find(What:="alpha", After:=Range("A1"), _
        LookIn:=xlValues, LookAt:=xlWhole, SearchOrder:=xlByRows, _
        SearchDirection:=xlNext, MatchCase:=False, MatchByte:=False, SearchFormat:=True)
    Range("F1").Value2 = FoundAddress(result)
    Set result = Range("A1:A4").FindNext(After:=Range("A2"))
    Range("F2").Value2 = FoundAddress(result)
    Set result = Range("A1:A4").FindPrevious(After:=Range("A3"))
    Range("F3").Value2 = FoundAddress(result)

    Application.FindFormat.NumberFormat = "0.00"
    Set result = Range("A1:A4").Find(What:="", After:=Range("A3"), _
        LookIn:=xlValues, LookAt:=xlWhole, SearchOrder:=xlByRows, _
        SearchDirection:=xlNext, MatchCase:=False, MatchByte:=False, SearchFormat:=True)
    Range("F4").Value2 = FoundAddress(result)

    Application.ReplaceFormat.Clear
    Application.ReplaceFormat.Font.Bold = False
    replaced = Range("A1:A4").Replace(What:="", Replacement:="", LookAt:=xlWhole, _
        SearchOrder:=xlByRows, MatchCase:=False, MatchByte:=False, _
        SearchFormat:=True, ReplaceFormat:=True)
    Range("F5").Value2 = replaced
    Range("F6").Value2 = Range("A2").Font.Bold & "|" & Range("A3").Font.Bold & "|" & Range("A4").Font.Bold
    Range("F7").Value2 = Range("A2").Value2 & "|" & Range("A3").Value2 & "|" & Range("A4").Value2
    Range("F8").Value2 = Range("A3").NumberFormat & "|" & Range("A4").NumberFormat

    Application.FindFormat.Clear
    Application.ReplaceFormat.Clear
End Sub

Private Function FoundAddress(ByVal result As Range) As String
    If result Is Nothing Then
        FoundAddress = "None"
    Else
        FoundAddress = result.Address
    End If
End Function

Attribute VB_Name = "JapaneseDatePictureParity"
Option Explicit

Public Sub ProbeJapaneseDatePictures()
    Dim index As Long
    For index = 1 To 7
        Debug.Print JapaneseDatePictureResult(index)
    Next
End Sub

Public Sub WriteJapaneseDatePictures()
    Dim index As Long
    For index = 1 To 7
        ThisWorkbook.Worksheets(1).Cells(index, 1).Value2 = JapaneseDatePictureResult(index)
    Next
End Sub

Private Function JapaneseDatePictureResult(ByVal index As Long) As String
    Select Case index
        Case 1
            JapaneseDatePictureResult = Format$(#4/30/2019#, "gggee") & "|" & Format$(#5/1/2019#, "gggee")
        Case 2
            JapaneseDatePictureResult = Format$(#1/7/1989#, "ge") & "|" & Format$(#1/8/1989#, "ge")
        Case 3
            JapaneseDatePictureResult = Format$(#12/24/1926#, "gge") & "|" & Format$(#12/25/1926#, "gge")
        Case 4
            JapaneseDatePictureResult = Format$(#7/29/1912#, "ggge") & "|" & Format$(#7/30/1912#, "ggge")
        Case 5
            JapaneseDatePictureResult = Format$(#4/3/2022#, "aaa aaaa oooo") & "|" & VBA.Format(#4/3/2022#, "ge (yyyy)")
        Case 6
            JapaneseDatePictureResult = Format$(#4/3/2022#, "\g \e \a \o")
        Case 7
            JapaneseDatePictureResult = Format$(#4/3/2022#, "ddd dddd mmm mmmm")
    End Select
End Function

Attribute VB_Name = "ResumeStatementProbe"
Option Explicit
Public Sub ResumeStatementCheck()
    Dim i As Long, divisor As Long, result As Long
    On Error GoTo Recover
    For i = 1 To 2
        If i = 1 Then
            Debug.Print "before retry"
            result = 12 / divisor
            Debug.Print result
        Else
            Debug.Print "before skip"
            Error 53: Debug.Print "after skip"
        End If
    Next i
    Call FailsInCallee
    Debug.Print "after call", Err.Number
    Exit Sub
Recover:
    Debug.Print "handler", Err.Number
    If Err.Number = 11 Then
        divisor = 3
        Resume 0
    End If
    Resume Next
End Sub

Private Sub FailsInCallee()
    Error 13
End Sub

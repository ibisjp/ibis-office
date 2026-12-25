Attribute VB_Name = "ErrorLineProbe"
Option Explicit

Public Sub ErrorLineParity()
    Debug.Print "initial", Erl
    On Error Resume Next
10: Err.Raise 7
    Debug.Print "local", Erl(), Err.Number
    Err.Clear
    Debug.Print "clear", Erl
20: NumberedFailure
    Debug.Print "callee", Erl, Err.Number
    On Error GoTo 0
    CheckResume
End Sub

Private Sub NumberedFailure()
40000: Err.Raise 13
End Sub

Private Sub CheckResume()
    On Error GoTo Catch
100: GoTo Fault
200:
Fault:
    Err.Raise 6
    Debug.Print "resumed", Erl, Err.Number
    Exit Sub
Catch:
    Debug.Print "handler", Erl, Err.Number
    Resume Next
End Sub

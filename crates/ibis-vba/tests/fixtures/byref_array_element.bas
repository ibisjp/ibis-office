Attribute VB_Name = "ByRefArrayElementProbe"
Private Values() As Long
Private PositionCalls As Long

Sub ArrayElementRefs()
    ReDim Values(-2 To -1, 5 To 6) As Long
    Values(-1, 6) = 7
    Update Values(Position(), 6), Values(-1, 6)
    Debug.Print Values(-1, 6), PositionCalls
    On Error Resume Next
    AssignThenRaise Values(-1, 6)
    Debug.Print Err.Number, Values(-1, 6)
    ReDim Preserve Values(-2 To -1, 5 To 7) As Long
    Debug.Print UBound(Values, 2), Values(-1, 6)
    Call UpdateCopy((Values(-1, 6)))
    Debug.Print Values(-1, 6)
End Sub

Private Function Position() As Long
    PositionCalls = PositionCalls + 1
    Position = -1
End Function

Private Sub Update(ByRef lhs As Long, ByRef rhs As Long)
    lhs = 42
    Debug.Print rhs, Values(-1, 6)
    On Error Resume Next
    ReDim Preserve Values(-2 To -1, 5 To 8) As Long
    Debug.Print Err.Number
    Err.Clear
    Erase Values
    Debug.Print Err.Number
    UpdateCopy rhs
End Sub

Private Sub AssignThenRaise(ByRef target As Long)
    target = 99
    Err.Raise 5
End Sub

Private Sub UpdateCopy(ByRef target As Long)
    target = target + 1
End Sub

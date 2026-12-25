Attribute VB_Name = "ArrayPreserveProbe"
Sub ArrayPreserve()
    Dim data() As Long, other As Variant
    ReDim data(0 To 1, -1 To 1)
    data(1, 0) = 8
    data(0, 1) = 9
    ReDim Preserve data(0 To 1, -1 To 0)
    ReDim Preserve data(0 To 1, -1 To 1)
    other = data
    data(1, 0) = 5
    Debug.Print other(1, 0), data(0, 1)
    On Error Resume Next
    ReDim Preserve data(0 To 2, -1 To 1)
    Debug.Print Err.Number, UBound(data), data(1, 0)
    Err.Clear
    Debug.Print data(2, 1)
    Debug.Print Err.Number
    Err.Clear
    Debug.Print UBound(data, 3)
    Debug.Print Err.Number
End Sub

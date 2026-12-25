Attribute VB_Name = "ArrayBoundsProbe"
Option Explicit
Option Base 1
Sub ArrayBounds()
    Dim samples() As Long, fixed(-2 To 0, 1 To 2) As Long, value As Variant
    Dim row As Variant, log As String
    Debug.Print IsArray(samples), TypeName(samples), VarType(samples)
    ReDim samples(2)
    samples(1) = 21
    ReDim Preserve samples(4)
    Debug.Print LBound(samples), UBound(samples, 1), samples(1), samples(4)
    ReDim samples(2)
    Debug.Print samples(1)
    fixed(-2, 1) = 1
    fixed(-1, 1) = 2
    fixed(0, 1) = 3
    fixed(-2, 2) = 4
    For Each row In fixed
        log = log & CStr(row)
    Next
    Debug.Print log, LBound(fixed), UBound(fixed, 2)
    ChangeFixed fixed
    Debug.Print fixed(-2, 1)
    Erase fixed, samples
    Debug.Print fixed(-2, 1), IsArray(samples)
    value = Array("x", "y")
    Debug.Print LBound(value), value(2)
    value = VBA.Array(3)
    Debug.Print LBound(value), value(0), VarType(value)
    value = VBA.Array()
    Debug.Print LBound(value), UBound(value)
    ReDim values(1 To 3) As String
    values(2) = "ok"
    Debug.Print values(2), VarType(values)
End Sub
Sub ChangeFixed(values() As Long)
    values(-2, 1) = 9
End Sub

Attribute VB_Name = "NumericSubtypeProbe"
Option Explicit
Public Sub NumericSubtypeCheck()
    Dim b As Byte, x As Single
    Dim entries(0) As Byte, values(0) As Single
    Debug.Print TypeName(b), VarType(b), Len(b)
    Debug.Print TypeName(x), VarType(x), LenB(x)
    Debug.Print VarType(entries), VarType(values)
    b = CByte(2.5)
    x = CSng(16777217)
    Debug.Print b, CLng(x), VarType(1.5!)
    Debug.Print TypeName(Not b), Not b, TypeName(-b), -b
    Debug.Print VarType(b + b), VarType(x + b), VarType(x + 1&)
    Debug.Print VarType(x / 2), VarType(x ^ 1)
    Debug.Print VarType(Int(-2.75!)), Fix(-2.75!)
    On Error Resume Next
    b = CByte(256)
    Debug.Print Err.Number, b
    Err.Clear
    b = CByte(255.4)
    Debug.Print Err.Number, b
    Err.Clear
    b = CByte(True)
    Debug.Print Err.Number, b
End Sub

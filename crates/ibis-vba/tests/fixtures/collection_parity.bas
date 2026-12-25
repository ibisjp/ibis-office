Attribute VB_Name = "CollectionParityProbe"
Option Explicit

Public Sub CollectionParity()
    Dim items As New Collection, entry As Variant
    items.Add "last", "C"
    items.Add Item:="first", Key:="A", Before:="c"
    items.Add 12, Key:="B", After:=1
    Debug.Print "count", items.Count, TypeName(items)
    For Each entry In items
        Debug.Print "entry", entry
    Next
    Debug.Print "lookup", items(2), items.Item("b")
    On Error Resume Next
    items.Add "duplicate", "a"
    Debug.Print "duplicate", Err.Number
    Err.Clear
    items.Remove 4
    Debug.Print "invalid position", Err.Number
    On Error GoTo 0
    items.Remove "B"
    Debug.Print "removed", items.Count, items(2)
End Sub

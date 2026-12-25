Attribute VB_Name = "WorksheetStructureProbe"
Option Explicit

Public Sub WorksheetStructureParity()
    Dim original As Worksheet, first As Worksheet, second As Worksheet
    Set original = Worksheets(1)
    Set first = Worksheets.Add(After:=original)
    Set second = Worksheets.Add(Before:=original, Type:=xlWorksheet)
    first.Range("B2").Value2 = 17
    Debug.Print "added", Worksheets.Count, first.Index, second.Index, second Is ActiveSheet
    first.Move Before:=second
    Debug.Print "before", first.Index, second.Index, original.Index
    original.Move After:=first
    Debug.Print "after", first.Index, original.Index, second.Index
    Debug.Print "identity", first Is Worksheets(1), first.Range("B2").Value2
End Sub

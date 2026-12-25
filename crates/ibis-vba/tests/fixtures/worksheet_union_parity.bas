Attribute VB_Name = "WorksheetUnionParityProbe"
Sub WorksheetUnionParity()
    Range("A2").Value2 = Union(Range("A8:B9"), Range("B9:C10")).Address
    Range("B2").Value2 = Union(Range("A8"), Range("A8")).Count
    Range("C2").Value2 = Union(Range("A8"), Range("A9")).Address
    Range("D2").Value2 = Range("A8").EntireRow.Address
    Range("A16").Value2 = Union(Range("A8:B9"), Range("B9:C10")).Count
    Range("B16").Value2 = Union(Range("A9"), Range("A8")).Address
    Range("C16").Value2 = Union(Range("A1"), Range("D1"), Range("A2")).Address
    Range("D16").Value2 = Union(Range("A1"), Range("A3"), Range("A2")).Address
End Sub

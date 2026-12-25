Option Explicit

Public Sub CaptureDefaultRangeShift()
    Range("B2").Value2 = 11
    Range("B2:B3").Insert
    Range("AA1").Value2 = Val(Range("B4").Value2)
    Range("AB1").Value2 = Val(Range("C2").Value2)

    Range("H2").Value2 = 22
    Range("H2:I2").Insert CopyOrigin:=xlFormatFromRightOrBelow
    Range("AA2").Value2 = Val(Range("H3").Value2)
    Range("AB2").Value2 = Val(Range("J2").Value2)

    Range("N2").Value2 = 33
    Range("N2:O3").Insert
    Range("AA3").Value2 = Val(Range("N4").Value2)
    Range("AB3").Value2 = Val(Range("P2").Value2)

    Range("B12").Value2 = 44
    Range("B12").Insert
    Range("AA4").Value2 = Val(Range("B13").Value2)
    Range("AB4").Value2 = Val(Range("C12").Value2)

    Range("B23").Value2 = 51
    Range("C21").Value2 = 52
    Range("B21:B22").Delete
    Range("AA5").Value2 = Range("B21").Value2

    Range("H22").Value2 = 61
    Range("J21").Value2 = 62
    Range("H21:I21").Delete
    Range("AA6").Value2 = Range("H21").Value2

    Range("N23").Value2 = 71
    Range("P21").Value2 = 72
    Range("N21:O22").Delete
    Range("AA7").Value2 = Range("N21").Value2

    Range("B32").Value2 = 81
    Range("C31").Value2 = 82
    Range("B31").Delete
    Range("AA8").Value2 = Range("B31").Value2
End Sub

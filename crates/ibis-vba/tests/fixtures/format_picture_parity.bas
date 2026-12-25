Attribute VB_Name = "FormatPictureParityProbe"
Option Explicit

Public Sub ProbeFormatPictures()
    Range("A1").Value2 = "Medium Date"
    Range("B1").Value2 = "[" & Format$(#1/19/2024#, "Medium Date") & "]"
    Range("A2").Value2 = "Medium Time afternoon"
    Range("B2").Value2 = "[" & Format$(#4:05:06 PM#, "Medium Time") & "]"
    Range("A3").Value2 = "Medium Time midnight"
    Range("B3").Value2 = "[" & Format$(#12:05:06 AM#, "Medium Time") & "]"
    Range("A4").Value2 = "Time with forced leading zero"
    Range("B4").Value2 = "[" & Format$(#4:05:06 PM#, "hh:nn AM/PM") & "]"
    Range("A5").Value2 = "Midpoint Format"
    Range("B5").Value2 = "[" & Format$(2.675, "0.00") & "]"
    Range("A6").Value2 = "Rounded-to-zero negative section"
    Range("B6").Value2 = "[" & Format$(-0.001, "0.00;(0.00);""zero""") & "]"
    Range("A7").Value2 = "More than one percent"
    Range("B7").Value2 = "[" & Format$(0.123, "0.0%%") & "]"
End Sub

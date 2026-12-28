' Snake Byte: example table of vpx-pyprocgame.
' It is written like any table that uses PinMAME. The rules are not here: they are in Python, in the folder pyprocgame.
Option Explicit
Randomize

Const cGameName = "snakebyte", UseSolenoids = 2, UseLamps = 1, UseSync = 0, HandleMech = 0
Const SSolenoidOn = "", SSolenoidOff = "", SFlipperOn = "", SFlipperOff = "", SCoin = ""
Const BallSize = 50, BallMass = 1

ExecuteGlobal GetTextFile("controller.vbs")
LoadVPM "01560000", "WPC.VBS", 3.36

Dim Trough

Sub Table1_Init
	vpmInit Me
	With Controller
		.GameName = cGameName
		.HandleKeyboard = 0
		.ShowTitle = 0
		.ShowDMDOnly = 1
		.ShowFrame = 0
		.Run GetPlayerHWnd
	End With
	vpmNudge.TiltSwitch = 14
	vpmNudge.Sensitivity = 5
	vpmNudge.TiltObj = Array(BumperL, BumperR, BumperM, SlingLeft, SlingRight)

	Set Trough = New cvpmBallStack
	Trough.InitSw 0, 31, 32, 33, 0, 0, 0, 0
	Trough.InitKick BallRelease, 180, 3
	Trough.Balls = 3

	Set Lights(11) = LP : Set Lights(12) = LY : Set Lights(13) = LT
	Set Lights(14) = LH : Set Lights(15) = LO : Set Lights(16) = LN
	Set Lights(17) = LShootAgain : Set Lights(18) = LHole
End Sub

Sub Table1_Exit : Controller.Stop : End Sub
Sub Table1_Paused : Controller.Pause = True : End Sub
Sub Table1_UnPaused : Controller.Pause = False : End Sub

' ---- What the game drives

SolCallback(1) = "Trough.SolOut"
SolCallback(2) = "SolHole"
SolCallback(17) = "SolFlasher"
SolCallback(sLRFlipper) = "SolRightFlipper"
SolCallback(sLLFlipper) = "SolLeftFlipper"
Set GICallback2 = GetRef("UpdateGI")

Sub SolHole(on_) : If on_ Then Hole.Kick 185, 12 : Controller.Switch(36) = 0 : End If : End Sub
Sub SolLeftFlipper(on_) : If on_ Then LeftFlipper.RotateToEnd Else LeftFlipper.RotateToStart : End If : End Sub
Sub SolRightFlipper(on_) : If on_ Then RightFlipper.RotateToEnd Else RightFlipper.RotateToStart : End If : End Sub
Sub SolFlasher(on_)
	Dim l
	For Each l In Array(LBL, LBR, LBM) : l.State = Abs(on_) : Next
End Sub
Sub UpdateGI(number, level)
	Dim l
	For Each l In Array(GI1, GI2, GI3, GI4, GI5, GI6, GI7, GI8, GI9) : l.State = level / 8 : Next
End Sub

' ---- What the ball touches

Sub Table1_KeyDown(ByVal keycode)
	If keycode = PlungerKey Then Plunger.PullBack
	If vpmKeyDown(keycode) Then Exit Sub
End Sub
Sub Table1_KeyUp(ByVal keycode)
	If keycode = PlungerKey Then Plunger.Fire
	If vpmKeyUp(keycode) Then Exit Sub
End Sub

Sub Drain_Hit : Trough.AddBall Me : End Sub
Sub Hole_Hit : Controller.Switch(36) = 1 : End Sub
Sub ShooterLane_Hit : Controller.Switch(25) = 1 : End Sub
Sub ShooterLane_UnHit : Controller.Switch(25) = 0 : End Sub
Sub TopLane_Hit : Controller.Switch(37) = 1 : End Sub
Sub TopLane_UnHit : Controller.Switch(37) = 0 : End Sub
Sub TargetP_Hit : vpmTimer.PulseSw 41 : End Sub
Sub TargetY_Hit : vpmTimer.PulseSw 42 : End Sub
Sub TargetT_Hit : vpmTimer.PulseSw 43 : End Sub
Sub TargetH_Hit : vpmTimer.PulseSw 44 : End Sub
Sub TargetO_Hit : vpmTimer.PulseSw 45 : End Sub
Sub TargetN_Hit : vpmTimer.PulseSw 46 : End Sub
Sub BumperL_Hit : vpmTimer.PulseSw 51 : End Sub
Sub BumperR_Hit : vpmTimer.PulseSw 52 : End Sub
Sub BumperM_Hit : vpmTimer.PulseSw 53 : End Sub
Sub SlingLeft_Slingshot : vpmTimer.PulseSw 61 : End Sub
Sub SlingRight_Slingshot : vpmTimer.PulseSw 62 : End Sub

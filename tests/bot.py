#!/usr/bin/env python3
"""bot.py TABLE.vbs OUT.vbs : adds a player to the script of a table, that presses the keys a person would press.

It inserts coins, starts a game, launches the ball and uses the flippers when a ball comes near. For tests only.
bot.py TABLE.vbs OUT.vbs [TOP [SECONDS]] : TOP is where the flippers start (part of the height), SECONDS ends VPX after that time."""
import re
import sys

BOT = r'''

' ---- Added by tests/bot.py: a player
Dim BotAt, BotStep, BotStill, BotKey(4), BotUp(4), BotLast : BotAt = 0 : BotStep = 0 : BotStill = 0 : BotLast = 0
Sub BotPress(i, k, ms)
	If BotUp(i) = 0 Then BotKey(i) = k : BotUp(i) = GameTime + ms : %(t)s_KeyDown k
End Sub
Sub BotTick()
	If GameTime < BotAt Then Exit Sub
	BotAt = GameTime + 15
	If %(end)s > 0 And GameTime > %(end)s Then QuitPlayer 2 : Exit Sub
	On Error Resume Next
	Dim b, i, w, h, lane, moving : w = %(t)s.Width : h = %(t)s.Height : lane = False : moving = False
	For i = 0 To 4
		If BotUp(i) > 0 And GameTime >= BotUp(i) Then BotUp(i) = 0 : %(t)s_KeyUp BotKey(i)
	Next
	For Each b In GetBalls
		If Abs(b.VelX) + Abs(b.VelY) > 1.5 Then moving = True
		If b.X > w * 0.86 And b.Y > h * 0.55 And Abs(b.VelY) < 0.3 Then lane = True
		If b.Y > h * %(top)s And b.Y < h * 0.945 And b.VelY > 0.5 And b.Z < 60 And b.X < w * 0.86 Then
			If b.X < w * 0.49 Then BotPress 1, LeftFlipperKey, 160
			If b.X > w * 0.40 Then BotPress 2, RightFlipperKey, 160
		End If
	Next
	If moving Then BotLast = GameTime
	If lane Then BotStill = BotStill + 1 Else BotStill = 0
	If BotStill > 60 Then BotStill = 0 : BotPress 3, PlungerKey, 800
	Select Case BotStep
		Case 0 : If GameTime > 9000 Then BotPress 0, AddCreditKey, 150 : BotStep = 1
		Case 1 : If GameTime > 10000 Then BotPress 0, AddCreditKey, 150 : BotStep = 2
		Case 2 : If GameTime > 11500 Then BotPress 0, StartGameKey, 200 : BotStep = 3 : BotLast = GameTime
		Case 3 : If GameTime > BotLast + 12000 Then BotPress 0, AddCreditKey, 150 : BotPress 3, PlungerKey, 800 : BotStep = 4
		Case 4 : If GameTime > BotLast + 13500 Then BotPress 0, StartGameKey, 200 : BotStep = 3 : BotLast = GameTime
	End Select
End Sub
'''


def main():
    with open(sys.argv[1], encoding='latin-1', newline='') as f:
        s = f.read().replace('\r\n', '\n')
    table = re.search(r'^\s*Sub\s+(\w+)_KeyDown\s*\(', s, re.M | re.I)[1]
    # core.vbs calls MotorCallback about 1000 times per second
    old = re.search(r'^\s*Set\s+MotorCallback\s*=\s*GetRef\s*\(\s*"(\w+)"\s*\)', s, re.M | re.I)
    s = re.sub(r'^(\s*Set\s+MotorCallback\s*=\s*GetRef\s*\(\s*")\w+', r'\1BotMotor', s, flags=re.M | re.I)
    s += BOT % {'t': table, 'top': sys.argv[3] if len(sys.argv) > 3 else '0.83', 'end': 1000 * int(sys.argv[4]) if len(sys.argv) > 4 else 0}
    s += 'Sub BotMotor() : %sBotTick : End Sub\n' % (old[1] + ' : ' if old else '')
    if not old:
        s += 'Set MotorCallback = GetRef("BotMotor")\n'
    with open(sys.argv[2], 'w', encoding='latin-1', newline='') as f:
        f.write(s.replace('\n', '\r\n'))


main()

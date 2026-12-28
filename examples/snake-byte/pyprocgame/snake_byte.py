"""Snake Byte: the rules of a small pinball, written in Python 3.

An example to start from. Read it from the bottom: `Game` is the machine, and each `Mode` is a set of rules that can be
added to the game or removed from it. A mode answers to the switches by the names of its functions:

    sw_targetP_active          the ball touches the target P
    sw_startButton_active_for_1s    the button has been held for a second

The names of the switches, coils and lamps are those of machine.yaml.
The documentation of pyprocgame: https://pyprocgame.pindev.org
"""
import os

from procgame import dmd
from procgame.dmd import font_named
from procgame.game import BasicGame, Mode
from procgame.modes import BallSave, Trough
from procgame.sound import SoundController

HERE = os.path.dirname(os.path.abspath(__file__))
BALLS = 3
WORD = 'PYTHON'


class Attract(Mode):
    """Nobody is playing."""

    def __init__(self, game):
        super().__init__(game, priority=1)
        big, small = font_named('Font09Bx7.dmd'), font_named('Font07x5.dmd')
        title = dmd.TextLayer(64, 11, big, 'center', opaque=True).set_text('SNAKE BYTE')
        start = dmd.TextLayer(64, 12, small, 'center', opaque=True).set_text('PRESS START', blink_frames=20)
        self.last = dmd.TextLayer(64, 12, small, 'center', opaque=True)
        self.layer = dmd.ScriptedLayer(128, 32, [
            {'seconds': 4.0, 'layer': title},
            {'seconds': 3.0, 'layer': start},
            {'seconds': 3.0, 'layer': self.last},
        ])

    def mode_started(self):
        best = self.game.best
        self.last.set_text(f'BEST {best:,}' if best else 'BE THE FIRST')
        # A lamp follows a pattern of 32 ticks of 1/32 second: here a light that runs along the word
        for i, letter in enumerate(WORD):
            self.game.lamps['target' + letter].schedule(0x000F000F << (2 * i) & 0xFFFFFFFF, 0, False)
        self.game.lamps.startButton.schedule(0xFFFF0000, 0, False)

    def mode_stopped(self):
        for lamp in self.game.lamps:
            lamp.disable()

    def sw_startButton_active(self, sw):
        if self.game.trough.is_full():
            self.game.start()
        else:
            self.game.search()
        return True


class Base(Mode):
    """The rules of a ball."""

    def __init__(self, game):
        super().__init__(game, priority=2)
        self.message = dmd.TextLayer(64, 11, font_named('Font09Bx7.dmd'), 'center', opaque=True)
        # The same function for several switches
        for letter in WORD:
            self.add_switch_handler('target' + letter, 'active', None, lambda sw, letter=letter: self.letter(letter))
        for name in ('bumperL', 'bumperR', 'bumperM'):
            self.add_switch_handler(name, 'active', None, self.bumper)
        for name in ('slingL', 'slingR'):
            self.add_switch_handler(name, 'active', None, lambda sw: self.game.score(10))

    def mode_started(self):
        game = self.game
        game.lamps.gi01.enable()
        game.enable_flippers(True)
        game.enable_bumpers(True)
        game.trough.launch_balls(1)
        # The ball comes back if it drains in the first 8 seconds, counted from the launch
        game.ball_save.start(num_balls_to_save=1, time=8, now=False)
        self.bumps = 0
        self.show_letters()

    def mode_stopped(self):
        self.game.enable_flippers(False)
        self.game.enable_bumpers(False)
        self.game.ball_save.disable()

    def say(self, text, seconds=1.5):
        """A message over the score."""
        self.message.set_text(text, seconds)
        self.layer = self.message
        self.cancel_delayed('message')
        self.delay('message', None, seconds, lambda: setattr(self, 'layer', None))

    def show_letters(self):
        player = self.game.current_player()
        for letter in WORD:
            lamp = self.game.lamps['target' + letter]
            lamp.enable() if letter in player.letters else lamp.schedule(0x0F0F0F0F)
        hole = self.game.lamps.hole
        hole.schedule(0x33333333) if player.jackpot else hole.disable()

    def letter(self, letter):
        """The snake eats a letter."""
        game, player = self.game, self.game.current_player()
        if letter in player.letters:
            game.score(500)
            return
        player.letters.add(letter)
        game.score(2_500 * player.multiplier)
        game.sound.play('letter')
        if len(player.letters) == len(WORD):
            player.jackpot = True
            self.say('HOLE IS LIT', 2)
            game.coils.flasher.schedule(0x0F0F0F0F, 1, True)
        else:
            self.say(''.join(c if c in player.letters else '-' for c in WORD))
        self.show_letters()

    # ---- The switches

    def sw_shooterLane_inactive_for_300ms(self, sw):
        self.game.sound.play('launch')

    def sw_topLane_active(self, sw):
        self.game.score(1_000)

    def sw_hole_active_for_500ms(self, sw):
        game, player = self.game, self.game.current_player()
        if player.jackpot:
            player.jackpot = False
            player.letters.clear()
            points = 50_000 * player.multiplier
            player.multiplier += 1
            game.score(points)
            game.sound.play('jackpot')
            game.coils.knocker.pulse()
            game.coils.flasher.schedule(0x55555555, 2, True)
            self.say(f'JACKPOT {points:,}', 2.5)
            self.show_letters()
        else:
            game.score(5_000)
        self.delay('eject', None, 1.0, game.coils.hole.pulse)

    def bumper(self, sw):
        self.bumps += 1
        self.game.score(110 * self.game.current_player().multiplier)
        self.game.sound.play('bumper')
        if self.bumps % 10 == 0:
            self.game.score(10_000)
            self.say(f'{self.bumps} BYTES')

    def sw_startButton_active(self, sw):
        game = self.game
        if game.ball == 1 and len(game.players) < 4:
            game.add_player()
            self.say(f'{len(game.players)} PLAYERS')
        return True

    def sw_startButton_active_for_2s(self, sw):
        """Held: a new game."""
        self.game.start()
        return True

    def sw_tilt_active(self, sw):
        self.say('TILT', 3)
        self.game.enable_flippers(False)
        self.game.ball_save.disable()
        return True


class Bonus(Mode):
    """Between two balls."""

    def __init__(self, game):
        super().__init__(game, priority=5)
        self.text = dmd.TextLayer(64, 11, font_named('Font09Bx7.dmd'), 'center', opaque=True)
        self.layer = self.text

    def mode_started(self):
        player = self.game.current_player()
        points = 1_000 * len(player.letters) * player.multiplier + 100 * self.game.base.bumps
        self.text.set_text(f'BONUS {points:,}')
        self.game.score(points)
        self.game.sound.play('bonus')
        self.delay('end', None, 2.5, self.finish)

    def finish(self):
        self.game.modes.remove(self)
        self.game.end_ball()


class Game(BasicGame):
    """The machine."""

    def __init__(self):
        super().__init__('wpc')
        self.load_config(os.path.join(HERE, 'machine.yaml'))
        self.balls_per_game = BALLS
        self.best = 0
        self.sound = SoundController(self)
        for name in ('letter', 'launch', 'jackpot', 'bumper', 'bonus'):
            self.sound.register_sound(name, os.path.join(HERE, 'sound', name + '.wav'))
        # Two modes of pyprocgame: the balls at rest under the playfield, and the ball that comes back
        self.trough = Trough(self, ['trough1', 'trough2', 'trough3'], 'trough1', 'trough', [], 'shooterLane', self.drained)
        self.ball_save = BallSave(self, self.lamps.shootAgain, 'shooterLane')
        self.trough.ball_save_callback = self.ball_save.launch_callback
        self.trough.num_balls_to_save = self.ball_save.get_num_balls_to_save
        self.ball_save.trough_enable_ball_save = self.trough.enable_ball_save
        self.attract, self.base, self.bonus = Attract(self), Base(self), Bonus(self)
        self.reset()

    def reset(self):
        super().reset()
        for mode in (self.trough, self.ball_save, self.attract):
            self.modes.add(mode)
        self.search()

    def search(self):
        """Sends back to the trough a ball that waits somewhere."""
        if self.switches.hole.is_active():
            self.coils.hole.pulse()

    def create_player(self, name):
        player = super().create_player(name)
        player.letters = set()
        player.multiplier = 1
        player.jackpot = False
        return player

    def start(self):
        for mode in (self.attract, self.base, self.bonus):
            self.modes.remove(mode)
        self.players = []
        self.start_game()
        self.add_player()
        self.start_ball()

    def ball_starting(self):
        super().ball_starting()
        self.modes.add(self.base)

    def drained(self):
        """The trough has all its balls again."""
        if self.base in self.modes.modes and self.trough.num_balls_in_play == 0:
            self.modes.remove(self.base)
            self.modes.add(self.bonus)

    def game_ended(self):
        super().game_ended()
        self.best = max([self.best] + [p.score for p in self.players])
        self.modes.add(self.attract)


def main():
    Game().run_loop()


if __name__ == '__main__':
    main()

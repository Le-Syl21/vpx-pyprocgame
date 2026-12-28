#!/usr/bin/env python3
"""make_table.py FOLDER : writes the table as a folder, that `vpxtool assemble` turns into a .vpx file.

Needs Pillow for the picture of the playfield. Only to build the example: `./make_table.sh`."""
import json
import math
import os
import sys

from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = sys.argv[1]
W, H = 952, 2162
LANE = 872  # Left side of the launch lane
MIDDLE = 446  # Between the flippers
LETTERS = {'P': (60, 860), 'Y': (60, 1000), 'T': (60, 1140), 'H': (832, 1140), 'O': (832, 1000), 'N': (832, 860)}
INSERTS = {k: (x + (95 if x < W / 2 else -95), y) for k, (x, y) in LETTERS.items()}
BUMPERS = {'L': (300, 560), 'R': (590, 560), 'M': (445, 740)}
HOLE = (445, 330)
SKIN, DARK, LIGHT, CREAM, RED = '#2f7d4f', '#12241c', '#8fd16a', '#f3ecd2', '#d9422e'


# ---- The picture

def picture():
    z = 2  # Twice as large, then reduced
    im = Image.new('RGB', (W * z, H * z), DARK)
    d = ImageDraw.Draw(im)
    font = lambda size: ImageFont.truetype(os.path.join(HERE, '../../fonts/DejaVuSans-Bold.ttf'), size * z)
    # Grid of a screen of text
    for x in range(0, W * z, 34 * z):
        d.line([(x, 0), (x, H * z)], fill='#183126', width=z)
    for y in range(0, H * z, 34 * z):
        d.line([(0, y), (W * z, y)], fill='#183126', width=z)

    def body(t):
        """The snake, from its tail near the flippers to its head at the hole."""
        y = 1640 - 1220 * t
        return MIDDLE + 235 * math.sin(t * math.pi * 3.1) * (1 - 0.35 * t), y
    n = 900
    for i in range(n):
        t = i / n
        x, y = body(t)
        r = (14 + 52 * min(1, t * 3)) * (1 if t < 0.93 else 1 + (t - 0.93) * 3)
        d.ellipse([(x - r - 6) * z, (y - r - 6) * z, (x + r + 6) * z, (y + r + 6) * z], fill='#07130d')
    for i in range(n):
        t = i / n
        x, y = body(t)
        r = (14 + 52 * min(1, t * 3)) * (1 if t < 0.93 else 1 + (t - 0.93) * 3)
        d.ellipse([(x - r) * z, (y - r) * z, (x + r) * z, (y + r) * z], fill=SKIN if (i // 14) % 3 else LIGHT)
    x, y = body(1)
    for side in (-1, 1):
        ex, ey = x + side * 44, y - 30
        d.ellipse([(ex - 16) * z, (ey - 16) * z, (ex + 16) * z, (ey + 16) * z], fill=CREAM)
        d.ellipse([(ex - 6) * z, (ey - 12) * z, (ex + 6) * z, (ey + 12) * z], fill='black')
    # The hole is its mouth
    hx, hy = HOLE
    d.ellipse([(hx - 44) * z, (hy - 44) * z, (hx + 44) * z, (hy + 44) * z], fill=RED)
    d.ellipse([(hx - 32) * z, (hy - 32) * z, (hx + 32) * z, (hy + 32) * z], fill='black')
    for c, (x, y) in INSERTS.items():
        d.ellipse([(x - 40) * z, (y - 40) * z, (x + 40) * z, (y + 40) * z], fill='#07130d')
        d.ellipse([(x - 35) * z, (y - 35) * z, (x + 35) * z, (y + 35) * z], fill='#c9b94a')
        d.text((x * z, y * z), c, font=font(46), fill=DARK, anchor='mm')
    d.text((MIDDLE * z, 1330 * z), 'SNAKE BYTE', font=font(92), fill=CREAM, anchor='mm', stroke_width=8 * z, stroke_fill='#07130d')
    d.text((MIDDLE * z, 1415 * z), 'SPELL PYTHON, THEN FEED THE SNAKE', font=font(23), fill=LIGHT, anchor='mm', stroke_width=5 * z, stroke_fill='#07130d')
    d.ellipse([(MIDDLE - 62) * z, (1745 - 62) * z, (MIDDLE + 62) * z, (1745 + 62) * z], fill='#07130d')
    d.ellipse([(MIDDLE - 56) * z, (1745 - 56) * z, (MIDDLE + 56) * z, (1745 + 56) * z], fill=RED)
    d.multiline_text((MIDDLE * z, 1745 * z), 'SHOOT\nAGAIN', font=font(24), fill=CREAM, anchor='mm', align='center')
    im.resize((W, H), Image.LANCZOS).save(os.path.join(OUT, 'images', 'playfield.webp'), quality=85)


# ---- The parts

parts = []


def part(kind, name, **fields):
    parts.append((kind, name, dict(fields, name=name)))


def points(shape, slingshot=()):
    return [{'x': float(x), 'y': float(y), 'z': 0.0, 'smooth': False, 'is_slingshot': i in slingshot, 'has_auto_texture': True, 'tex_coord': 0.0, 'is_locked': False, 'editor_layer': 0, 'editor_layer_name': '', 'editor_layer_visibility': True} for i, (x, y) in enumerate(shape)]


def wall(name, shape, height=50.0, top='Wood', side='Wood', hit=False, slingshot=(), force=0.0, elasticity=0.3):
    part('Wall', name, hit_event=hit, is_droppable=False, is_flipbook=False, is_bottom_solid=True, is_collidable=True, is_timer_enabled=False, timer_interval=100, threshold=1.0,
         image='', side_image='', side_material=side, top_material=top, slingshot_material=side, height_bottom=0.0, height_top=height, display_texture=False, slingshot_force=force,
         slingshot_threshold=1.0, elasticity=elasticity, elasticity_falloff=0.0, friction=0.2, scatter=0.0, is_top_bottom_visible=True, slingshot_animation=True, is_side_visible=True,
         disable_lighting_top=0.0, disable_lighting_below=1.0, is_reflection_enabled=True, physics_material='', overwrite_physics=True, drag_points=points(shape, slingshot))


def circle(x, y, r, n=16, start=0.0, end=2 * math.pi):
    return [(x + r * math.cos(start + (end - start) * i / n), y + r * math.sin(start + (end - start) * i / n)) for i in range(n if end - start > 6.2 else n + 1)]


def light(name, x, y, color, r=45.0, falloff=70.0, intensity=20.0, bulb=False, blink=100, height=0.0):
    part('Light', name, center={'x': float(x), 'y': float(y)}, height=height, falloff_radius=falloff, falloff_power=2.0, state_u32=0, state=0.0, color=color, color2=color, is_timer_enabled=False,
         timer_interval=100, blink_pattern='10', image='' if bulb else 'playfield', blink_interval=blink, intensity=intensity, transmission_scale=0.5 if bulb else 0.0, surface='', is_backglass=False, depth_bias=0.0,
         fade_speed_up=1.0, fade_speed_down=0.5, is_bulb_light=bulb, is_image_mode=False, show_bulb_mesh=False, has_static_bulb_mesh=False, show_reflection_on_ball=True, mesh_radius=20.0,
         bulb_modulate_vs_add=0.9, bulb_halo_height=28.0, shadows='none', fader='linear', visible=True, drag_points=points(circle(x, y, r)))


def kicker(name, x, y, r=25.0, look='invisible', enabled=True):
    part('Kicker', name, center={'x': float(x), 'y': float(y)}, radius=r, is_timer_enabled=False, timer_interval=100, material='Metal', surface='', is_enabled=enabled, kicker_type=look, scatter=0.0,
         hit_accuracy=0.8, hit_height=40.0, orientation=0.0, fall_through=False, legacy_mode=False)


def trigger(name, x, y, look='wire_a'):
    part('Trigger', name, center={'x': float(x), 'y': float(y)}, radius=25.0, rotation=0.0, wire_thickness=0.0, scale_x=1.0, scale_y=1.0, is_timer_enabled=False, timer_interval=100, material='Metal',
         surface='', is_visible=True, is_enabled=True, hit_height=50.0, shape=look, anim_speed=1.0, is_reflection_enabled=True, drag_points=points([(x - 22, y - 30), (x + 22, y - 30), (x + 22, y + 30), (x - 22, y + 30)]))


def flipper(name, x, start, end):
    part('Flipper', name, center={'x': float(x), 'y': 1800.0}, base_radius=21.5, end_radius=13.0, flipper_radius_max=147.0, override_physics=0, mass=1.0, is_timer_enabled=False,
         timer_interval=100, surface='', material='Plastic', rubber_material='Rubber', rubber_thickness_int=0, rubber_thickness=7.0, rubber_height_int=0, rubber_height=19.0, rubber_width_int=0, rubber_width=24.0,
         strength=2600.0, elasticity=0.8, elasticity_falloff=0.43, friction=0.6, ramp_up=3.0, scatter=0.0, torque_damping=0.75, torque_damping_angle=6.0, flipper_radius_min=0.0, is_visible=True,
         is_enabled=True, height=50.0, image='', is_reflection_enabled=True, start_angle=start, end_angle=end, **{'return': 0.058})


def table():
    # The two timers that the VPinMAME scripts look for
    for name, ms in (('PinMAMETimer', 10), ('PulseTimer', 40)):
        part('Timer', name, center={'x': -100.0, 'y': 100.0 + ms}, is_timer_enabled=True, timer_interval=ms, backglass=False)
    # Outside: two rounded corners at the top; the ball comes from the lane and goes around
    wall('CornerRight', [(W, 0), (W, 420)] + circle(W - 420, 420, 420, 14, 0, -math.pi / 2) + [(W - 420, 0)])
    wall('CornerLeft', [(0, 0), (400, 0)] + circle(400, 400, 400, 14, -math.pi / 2, -math.pi)[1:] + [(0, 420)])
    wall('SideLeft', [(0, 420), (22, 440), (22, 1470), (0, 1470)])
    wall('LaneWall', [(LANE - 18, 470), (LANE, 470), (LANE, H), (LANE - 18, H)])
    wall('LaneEnd', [(LANE, 2080), (W, 2080), (W, H), (LANE, H)])
    # The guides that bring the ball to the flippers, and the way to the drain
    wall('GuideLeft', [(0, 1470), (22, 1470), (60, 1540), (60, 1612), (266, 1752), (252, 1790), (0, 1680)])
    wall('GuideRight', [(LANE - 18, 1470), (LANE - 18, 1680), (640, 1790), (626, 1752), (832, 1612), (832, 1540)])
    wall('ApronLeft', [(0, 1900), (MIDDLE - 50, 2085), (MIDDLE - 50, H), (0, H)], 30.0, 'Dark', 'Dark')
    wall('ApronRight', [(MIDDLE + 50, 2085), (LANE - 18, 1900), (LANE - 18, H), (MIDDLE + 50, H)], 30.0, 'Dark', 'Dark')
    wall('SlingLeft', [(150, 1420), (170, 1415), (262, 1600), (245, 1615), (150, 1555)], 45.0, 'Plastic', 'Rubber', True, (1,), 45.0)
    wall('SlingRight', [(742, 1420), (742, 1555), (647, 1615), (630, 1600), (722, 1415)], 45.0, 'Plastic', 'Rubber', True, (3,), 45.0)
    for c, (x, y) in LETTERS.items():
        side = 1 if x < W / 2 else -1
        wall('Target' + c, [(x - 38 * side, y - 34), (x, y - 34), (x, y + 34), (x - 38 * side, y + 34)][::side], 45.0, 'Target', 'Target', True, elasticity=0.5)
    for c, (x, y) in BUMPERS.items():
        part('Bumper', 'Bumper' + c, center={'x': float(x), 'y': float(y)}, radius=45.0, is_timer_enabled=False, timer_interval=200, threshold=1.0, force=12.0, scatter=0.0, height_scale=90.0,
             ring_speed=0.5, orientation=0.0, ring_drop_offset=0.0, cap_material='Target', base_material='Plastic', socket_material='Dark', ring_material='Metal', surface='', is_cap_visible=True,
             is_base_visible=True, is_ring_visible=True, is_socket_visible=True, hit_event=True, is_collidable=True, is_reflection_enabled=True)
        light('LB' + c, x, y, '#ffd070', 170.0, 165.0, 12.0, True, height=60.0)
    for x in (380, 510):
        wall(f'Post{x}', circle(x, 250, 11, 10), 50.0, 'Plastic', 'Rubber', elasticity=0.7)
    flipper('LeftFlipper', 284.0, 121.0, 70.0)
    flipper('RightFlipper', 608.0, -121.0, -70.0)
    kicker('Drain', MIDDLE, 2125, 40.0)
    kicker('BallRelease', (LANE + W) / 2, 1880, enabled=False)
    kicker('Hole', *HOLE, 27.0, 'hole')
    trigger('ShooterLane', (LANE + W) / 2, 1930)
    trigger('TopLane', 445, 175)
    part('Plunger', 'Plunger', center={'x': (LANE + W) / 2, 'y': 2078.0}, width=25.0, height=20.0, z_adjust=0.0, stroke=120.0, speed_pull=3.0, speed_fire=140.0, plunger_type='modern', anim_frames=1,
         material='Metal', image='', mech_strength=85.0, is_mech_plunger=True, auto_plunger=False, park_position=0.16666667, scatter_velocity=0.0, momentum_xfer=1.0, is_timer_enabled=False,
         timer_interval=100, is_visible=True, is_reflection_enabled=True, surface='', tip_shape='0 .34; 2 .6; 3 .64; 5 .7; 7 .84; 8 .88; 9 .9; 11 .92; 14 .92; 39 .84', rod_diam=0.6, ring_gap=2.0,
         ring_diam=0.94, ring_width=3.0, spring_diam=0.77, spring_gauge=1.38, spring_loops=8.0, spring_end_loops=2.5)
    for c, (x, y) in INSERTS.items():
        light('L' + c, x, y, '#ffe060', 35.0, 60.0, 12.0)
    light('LShootAgain', MIDDLE, 1745, '#ff5030', 56.0, 90.0, 40.0)
    light('LHole', *HOLE, '#ff3018', 175.0, 170.0, 12.0, True, height=30.0)
    for i, (x, y) in enumerate([(120, 1500), (775, 1500), (100, 700), (795, 700), (180, 300), (720, 300), (MIDDLE, 1100), (250, 1300), (640, 1300)]):
        light(f'GI{i + 1}', x, y, '#fff0d0', 480.0, 470.0, 1.6, True, height=60.0)


MATERIALS = {'Playfield': ('#ffffff', 0.4), 'Wood': ('#5b3a22', 0.3), 'Dark': ('#16302a', 0.3), 'Plastic': ('#f3ecd2', 0.5), 'Target': ('#d9422e', 0.5), 'Rubber': ('#101010', 0.1), 'Metal': ('#c8ccd0', 0.8)}


def main():
    os.makedirs(os.path.join(OUT, 'gameitems'), exist_ok=True)
    os.makedirs(os.path.join(OUT, 'images'), exist_ok=True)

    def write(name, value):
        with open(os.path.join(OUT, name), 'w', encoding='utf-8') as f:
            json.dump(value, f, indent=1)

    picture()
    table()
    for kind, name, fields in parts:
        write(f'gameitems/{kind}.{name}.json', {kind: fields})
    write('gameitems.json', [{'file_name': f'{kind}.{name}.json', 'is_locked': False, 'editor_layer': 0, 'editor_layer_name': 'Layer_1', 'editor_layer_visibility': True} for kind, name, _ in parts])
    write('images.json', [{'name': 'playfield', 'path': 'playfield.webp', 'alpha_test_value': 1.0}])
    write('collections.json', [])
    write('materials.json', [{'name': n, 'type': 'metal' if n == 'Metal' else 'basic', 'wrap_lighting': 0.0, 'roughness': gloss, 'glossy_image_lerp': 1.0, 'thickness': 0.05, 'edge': 1.0, 'edge_alpha': 1.0, 'opacity': 1.0,
                               'base_color': c, 'glossy_color': '#404040', 'clearcoat_color': '#000000', 'opacity_active': False, 'elasticity': 0.0, 'elasticity_falloff': 0.0, 'friction': 0.0, 'scatter_angle': 0.0,
                               'refraction_tint': '#ffffff'} for n, (c, gloss) in MATERIALS.items()])
    with open(os.path.join(OUT, 'gamedata.json'), encoding='utf-8') as f:
        g = json.load(f)
    g.update(image='playfield', playfield_material='Playfield', backdrop_color='#101814', display_backdrop=False, light_emission_scale=4000000.0, light_height=5000.0, light_range=8000.0, light_ambient='#303030', env_emission_scale=2.0,
             bloom_strength=0.4, friction=0.12, elastic_falloff=0.2, scatter=0.2, show_grid=False, playfield_reflection_strength=0.3, glass_top_height=300.0, glass_bottom_height=200.0)
    for screen, view in (('desktop', dict(rotation=0.0, inclination=48.0, fov=45.0, offset_y=20.0, offset_z=-200.0)),
                         ('fullscreen', dict(rotation=270.0, inclination=10.0, layback=45.0, fov=24.0, offset_x=0.0, offset_y=0.0, offset_z=-60.0, scale_x=1.0, scale_y=1.15))):
        g.update({f'bg_{k}_{screen}': v for k, v in dict(view, view_mode='legacy').items()})
    write('gamedata.json', g)
    with open(os.path.join(OUT, 'info.json'), encoding='utf-8') as f:
        info = json.load(f)
    info.update(table_name='Snake Byte', author_name='Sylvain Gargasson', table_version='1.0', table_description='Example table of vpx-pyprocgame: its rules are in Python 3, in the folder pyprocgame', table_rules='Spell PYTHON, then feed the snake')
    write('info.json', info)
    with open(os.path.join(HERE, 'table.vbs'), encoding='utf-8', newline='') as f, open(os.path.join(OUT, 'script.vbs'), 'w', encoding='utf-8', newline='') as o:
        o.write(f.read().replace('\r\n', '\n').replace('\n', '\r\n'))


main()

"""Images des formes. Usage : blender -b -P rendu.py -- DOSSIER [NOM...]"""
import json
import math
import sys
from pathlib import Path

import bpy
from mathutils import Vector

DIR = Path(sys.argv[sys.argv.index("--") + 1])
ONLY = sys.argv[sys.argv.index("--") + 2 :]


def rgb(text):
    lin = lambda v: v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
    return [lin(int(text[i : i + 2], 16) / 255) for i in (0, 2, 4)] + [1]


# Fond et couleur de l'élément choisi : palette des menus. Matières : couleur, métal, rugosité.
THEMES = {
    "nuit": dict(back="0b1220", active="ff4fb0", key=9, rim=16, ambient=0.5, roles=dict(
        Carbon=("3a4658", 0.2, 0.42), Metal=("aab6c6", 0.9, 0.32), Copper=("d08a4e", 0.9, 0.4),
        Plastic=("5fb4e8", 0, 0.4), Board=("2f8f86", 0, 0.5), Chip=("2b333f", 0, 0.45),
        Wrap=("e0a53a", 0, 0.45), Lens=("0c1a3a", 0.2, 0.08))),
    "jour": dict(back="ffffff", active="b8006e", key=9, rim=7, ambient=0.75, roles=dict(
        Carbon=("2a313c", 0.1, 0.5), Metal=("8d98a8", 0.8, 0.35), Copper=("b8682c", 0.8, 0.4),
        Plastic=("1f78b4", 0, 0.4), Board=("1f7a70", 0, 0.5), Chip=("14181f", 0, 0.5),
        Wrap=("d98e1f", 0, 0.5), Lens=("101c40", 0.2, 0.08))),
}


def scene(theme, size, eye, target, ortho):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.engine = "CYCLES"
    s.cycles.samples, s.cycles.use_denoising = 48, True
    s.render.threads_mode, s.render.threads = "FIXED", 8
    s.render.resolution_x, s.render.resolution_y = size
    s.view_settings.view_transform = "Standard"
    s.render.film_transparent = False
    t = THEMES[theme]
    # Fond uni pour la caméra, lumière douce pour les pièces.
    world = s.world = bpy.data.worlds.new("fond")
    world.use_nodes = True
    n, link = world.node_tree.nodes, world.node_tree.links
    n.clear()
    out, mix, ray = (n.new(k) for k in ("ShaderNodeOutputWorld", "ShaderNodeMixShader", "ShaderNodeLightPath"))
    soft, flat = n.new("ShaderNodeBackground"), n.new("ShaderNodeBackground")
    soft.inputs[0].default_value, soft.inputs[1].default_value = (0.8, 0.88, 1, 1), t["ambient"]
    flat.inputs[0].default_value = rgb(t["back"])
    link.new(ray.outputs["Is Camera Ray"], mix.inputs[0])
    link.new(soft.outputs[0], mix.inputs[1])
    link.new(flat.outputs[0], mix.inputs[2])
    link.new(mix.outputs[0], out.inputs[0])
    aim = Vector(target)
    for at, power, wide in (((0.35, 0.45, 0.8), t["key"], 0.5), ((-0.7, -0.5, 0.45), t["rim"], 0.35), ((0.6, -0.7, 0.1), t["key"] / 3, 0.5)):
        lamp = bpy.data.lights.new("l", "AREA")
        lamp.energy, lamp.size = power, wide
        o = bpy.data.objects.new("l", lamp)
        o.location = aim + Vector(at)
        o.rotation_euler = (aim - o.location).to_track_quat("-Z", "Y").to_euler()
        s.collection.objects.link(o)
    cam = bpy.data.cameras.new("c")
    cam.type, cam.ortho_scale = "ORTHO", ortho
    o = s.camera = bpy.data.objects.new("c", cam)
    o.location = aim + Vector(eye)
    o.rotation_euler = (aim - o.location).to_track_quat("-Z", "Y").to_euler()
    s.collection.objects.link(o)
    return t


def material(name, color, metal, rough):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = rgb(color)
    b.inputs["Metallic"].default_value, b.inputs["Roughness"].default_value = metal, rough
    return m


def drone(t, name, apart=0, at=(0, 0, 0), lit=()):
    roles = list(t["roles"])
    plain = [material(r, *t["roles"][r]) for r in roles]
    pink = [material(r + "*", t["active"], 0, 0.45) for r in roles]
    for p in json.loads((DIR / f"{name}.json").read_text()):
        mesh = bpy.data.meshes.new(p["slot"])
        mesh.from_pydata(p["points"], [], p["faces"])
        on = p["slot"].split(".")[0] in lit
        for m in pink if on else plain:
            mesh.materials.append(m)
        for face, role in zip(mesh.polygons, p["roles"]):
            face.material_index = roles.index(role)
        mesh.shade_smooth()
        mesh.set_sharp_from_angle(angle=math.radians(35))
        o = bpy.data.objects.new(p["slot"], mesh)
        o.location = Vector(at) + apart * Vector(p["apart"])
        bpy.context.scene.collection.objects.link(o)


def shot(file):
    bpy.context.scene.render.filepath = str(DIR / file)
    bpy.ops.render.render(write_still=True)


VIEW = (0.75, -0.62, 0.55)
for theme in THEMES:
    if not ONLY or f"assemble-{theme}" in ONLY:
        drone(scene(theme, (1600, 1000), VIEW, (0, 0, 0.012), 0.37), "x")
        shot(f"assemble-{theme}.png")
    if not ONLY or f"eclate-{theme}" in ONLY:
        drone(scene(theme, (1700, 1400), (0.72, -0.5, 0.62), (0.01, 0, 0.03), 0.50), "x", 1, lit=("battery",))
        shot(f"eclate-{theme}.png")
if not ONLY or "formes" in ONLY:
    t = scene("nuit", (2000, 700), (0.02, 0, 1), (0, 0, 0), 1.18)
    # Avant du drone vers le haut de l'image.
    bpy.context.scene.camera.rotation_euler = (0, 0, -math.pi / 2)
    bpy.context.scene.camera.location = (0, 0, 1)
    for i, name in enumerate(("x", "etire", "deadcat", "deux-pales")):
        drone(t, name, at=(0, 0.42 - 0.28 * i, 0), lit=("arm",))
    shot("formes.png")

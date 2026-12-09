#!/bin/bash
# shellcheck disable=SC2086
# ExtendedAE in-game test suite; runs via tests/ingame.sh against a local singleplayer game only.
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  exec "$(cd "$(dirname "$0")/../../.." && pwd)/tests/ingame.sh" "$0"
fi
. "$KIT_ROOT/tests/ae2/lib.sh"

# X Y Z SIDE=part ...: a cable bus holding a cable (EAE_CABLE, fluix glass by default) and those parts (sides 0 down, 1 up, 2 north, 3 south, 4 west, 5 east).
eae_bus_cell(){
  local at="$1 $2 $3" nbt="cable:\"${EAE_CABLE:-ae2:fluix_glass_cable}\"" p; shift 3
  for p in "$@"; do nbt="$nbt,p${p%%=*}:{id:\"${p#*=}\"}"; done
  cmd "setblock $at minecraft:air"; cmd "setblock $at ae2:cable_bus{$nbt}"
}
# X Y Z: the item total of a container.
eae_count(){ c container "$@" | python3 -c 'import json, sys; print(sum(s["count"] for s in json.load(sys.stdin).get("slots", []) if s))'; }
# X Y Z SLOT: "item xcount" of one container slot, or "empty".
eae_slot(){
  c container "$1" "$2" "$3" | python3 -c '
import json, sys
slots = json.load(sys.stdin).get("slots", [])
n = int(sys.argv[1])
s = slots[n] if n < len(slots) else None
print("%s x%d" % (s["item"], s["count"]) if s else "empty")' "$4"
}
eae_slots(){ c container "$@" | python3 -c 'import json, sys; print(len(json.load(sys.stdin).get("slots", [])))'; }
# N: the open menu's container slot N (id 100000 + N) as "x y", the top-left of the widget the game drew.
eae_widget(){
  c ui | python3 -c '
import json, sys
for w in json.load(sys.stdin)["widgets"]:
    if w["id"] == "slot-%d" % (100000 + int(sys.argv[1])):
        print(int(w["bounds"][0]), int(w["bounds"][1]))' "$1"
}
# N: the item the open menu holds in container slot N, or "-".
eae_menu_item(){
  c menu | python3 -c '
import json, sys
n = 100000 + int(sys.argv[1])
print(next((s["stack"]["item"] for s in json.load(sys.stdin)["slots"] if s["slot"] == n and s["stack"]), "-"))' "$1"
}
# The top-left of the open menu's lowest container slot widget, which on an io bus is the first upgrade card slot.
eae_first_widget(){
  c ui | python3 -c '
import json, sys
ws = [w for w in json.load(sys.stdin)["widgets"] if w["id"].startswith("slot-") and int(w["id"][5:]) >= 100000]
w = min(ws, key=lambda w: int(w["id"][5:]), default=None)
print(int(w["bounds"][0]), int(w["bounds"][1])) if w else print()'
}
# Number of container slots (ids 100000 and up) in the open menu's widgets.
eae_menu_slots(){ c ui | python3 -c 'import json, sys; print(sum(1 for w in json.load(sys.stdin)["widgets"] if w["id"].startswith("slot-") and int(w["id"][5:]) >= 100000))'; }
# The open screen's title text.
eae_title(){ c screen | python3 -c 'import json, sys; print("".join(t["text"] for t in json.load(sys.stdin).get("title", [])))'; }
# X Y Z HOTBAR: opens the io bus screen of the cable bus's west part and sets config cell 0 to the item in hotbar slot HOTBAR.
eae_bus_config(){
  local x=$1 y=$2 z=$3 hotbar=$4 sx sy
  c tp "$((x + 1)).5" "$y" "$z.5" >/dev/null; w 5
  c look-at "$x.19" "$y.74" "$z.5" >/dev/null; w 3
  c interact "$x" "$y" "$z" >/dev/null; w 8
  read -r sx sy _ <<< "$(eae_first_widget)"
  [ -n "$sx" ] || { no "the bus screen at $x $y $z opened" "$(c screen | head -c 300)"; c close >/dev/null; return 1; }
  c click-slot "$hotbar" >/dev/null; w 2; c click-at "$((sx - 170))" "$((sy + 29))" >/dev/null; w 2; c click-slot "$hotbar" >/dev/null; w 3
  c close >/dev/null; w 3
}
# SHOT X0 Y0 X1 Y1: counts of near-white and missing-texture magenta pixels in a GUI-pixel box of the last screenshot, scaled to the image.
eae_pixels(){
  python3 - "$1" "$2" "$3" "$4" "$5" "$6" <<'PY'
import sys
from PIL import Image
path, gw, x0, y0, x1, y1 = sys.argv[1], float(sys.argv[2]), *map(float, sys.argv[3:7])
im = Image.open(path).convert("RGB")
k = im.width / gw
white = magenta = 0
for x in range(int(x0 * k), int(x1 * k)):
    for y in range(int(y0 * k), int(y1 * k)):
        r, g, b = im.getpixel((x, y))
        white += r > 235 and g > 235 and b > 235
        magenta += r > 200 and g < 60 and b > 200
print(white, magenta)
PY
}
eae_gui_width(){ c ui | python3 -c 'import json, sys; print(json.load(sys.stdin)["gui_size"][0])'; }
# N: the drive's cell N look string, as `data get` shows it ("1k_item_cell:1", "extendedae:block/drive/infinity_cell:2").
eae_cell_look(){ ae2say data get block $ME_DRIVE | python3 -c 'import re, sys; m = re.search(r"cells: \[([^\]]*)\]", sys.stdin.read()); print([s.strip().strip("\"") for s in m.group(1).split(",")][int(sys.argv[1])])' "$1"; }
# ITEM: how many the player carries.
eae_have(){ c inventory | python3 -c 'import json, sys; print(json.load(sys.stdin)["counts"].get(sys.argv[1], 0))' "$1"; }
# KIND: the open access terminal screen's "ox oy rows", worked out from the first inventory slot (ex: 209 wide, inventory at 22; ae2: 195 wide, inventory at 8).
eae_pat_geom(){
  c ui | python3 -c '
import json, sys
d = json.load(sys.stdin)
W, H = d["gui_size"]
kind = sys.argv[1]
w9 = next((w for w in d["widgets"] if w["id"] == "slot-9"), None)
if not w9:
    sys.exit()
x9, y9 = w9["bounds"][:2]
for rows in range(2, 40):
    h = 148 + 18 * rows if kind == "ex" else 114 + 18 * rows
    oy = int((H - h) / 2)
    y = oy + h - 82 if kind == "ex" else oy + 32 + 18 * rows
    if int(y) == int(y9):
        print(int(x9 - (22 if kind == "ex" else 8)), oy, rows)
        break' "$1"
}
# SHOT GUIW X Y: "green", "dim" or "plain" for the 16x16 slot at GUI point X Y by its four corner pixels, then the count of pixels unlike them ("ink": an item is drawn).
eae_slot_look(){
  python3 - "$@" <<'PY'
import sys
from PIL import Image
path, gw, x, y = sys.argv[1], float(sys.argv[2]), float(sys.argv[3]), float(sys.argv[4])
im = Image.open(path).convert("RGB")
k = im.width / gw
def px(dx, dy): return im.getpixel((int((x + dx + 0.5) * k), int((y + dy + 0.5) * k)))
corners = [px(0, 0), px(15, 0), px(0, 15), px(15, 15)]
r, g, b = (sum(c[i] for c in corners) / 4 for i in range(3))
look = "green" if g - r > 40 and g - b > 40 else "dim" if r < 110 and abs(r - g) < 12 else "plain"
ink = sum(1 for ix in range(2, 14) for iy in range(2, 14) if sum(abs(px(ix, iy)[i] - (r, g, b)[i]) for i in range(3)) > 90)
print(look, ink)
PY
}
# SHOT: the count of pure red pixels in the whole frame.
eae_red(){ python3 - "$1" <<'PY'
import sys
from PIL import Image
print(sum(1 for r, g, b in Image.open(sys.argv[1]).convert("RGB").getdata() if r > 200 and g < 40 and b < 40))
PY
}
# SHOT GUIW X0 Y0 X1 Y1: a short hash of a GUI-pixel box of a screenshot.
eae_crop_hash(){ python3 - "$@" <<'PY'
import hashlib, sys
from PIL import Image
path, gw, x0, y0, x1, y1 = sys.argv[1], float(sys.argv[2]), *map(float, sys.argv[3:7])
im = Image.open(path).convert("RGB")
k = im.width / gw
print(hashlib.md5(im.crop((int(x0 * k), int(y0 * k), int(x1 * k), int(y1 * k))).tobytes()).hexdigest()[:10])
PY
}
# X Y Z: teleports the player to the point, retrying until the game's own state reports its block (a tp can be dropped while a screen closes).
eae_stand(){
  local i bp want="$(python3 -c 'import math, sys; print([math.floor(float(sys.argv[1])), math.floor(float(sys.argv[3]))])' "$@")"
  for i in 1 2 3 4 5; do
    c release >/dev/null; cmd "tp @s $1 $2 $3"; w 6
    bp=$(c state | python3 -c 'import json, sys; p = json.load(sys.stdin)["player"]["block_pos"]; print([p[0], p[2]])')
    [ "$bp" = "$want" ] && return 0
  done
  echo "  eae_stand: wanted $want, the player is at $bp"; return 1
}
# X Y Z: stands on top of a cable bus and opens the part on its up side.
eae_open_up(){ eae_stand "$1.5" 101 "$3.5"; c look-at "$1.5" 100.97 "$3.5" >/dev/null; w 3; c interact "$1" "$2" "$3" >/dev/null; w 15; }
# SIDE X Y Z: faces a cable bus from 3 blocks west (WEST of x, on the pad) at the part's plate on the west side, and sneak-uses the held item.
eae_sneak_west(){ eae_stand "$(($1 - 2)).5" 100 "$3.5"; c look-at "$1.1" 100.5 "$3.5" >/dev/null; w 3; c interact "$1" "$2" "$3" --sneak >/dev/null; w 8; }
# X Y Z: stands on top of a cable bus and sneak-uses the held item on the up side.
eae_sneak_up(){ eae_stand "$1.5" 101 "$3.5"; c look-at "$1.5" 100.97 "$3.5" >/dev/null; w 3; c interact "$1" "$2" "$3" --sneak >/dev/null; w 8; }
# N: the line of an access terminal's rows the provider's slot row at offset N shows on, scrolled to the bottom, with ROWS lines: after one header line.
eae_line(){ if [ "$2" -ge 5 ]; then echo $((1 + $1 / 9)); else echo $(($2 - 1 - (27 - $1) / 9)); fi; }
# X Y Z: stands 2 blocks north of a block and faces it.
eae_from_north(){ eae_stand "$1.5" "$2" "$(($3 - 2)).5"; c look-at block "$1" "$2" "$3" >/dev/null; w 3; }

section "extendedae: ME network fixture"
pad 20 -4 36 14 100
c tp 28 101 8 >/dev/null; w 20
me_network 24 100 0
me_online "extendedae fixture controller is online" $ME_CONTROLLER
me_online "extendedae fixture drive is online" $ME_DRIVE

section "extendedae: slice 1 extended pattern provider joins the network and holds 36 patterns"
cmd "setblock $ME_PORT extendedae:ex_pattern_provider"
cmd "setblock 26 100 3 ae2:1k_crafting_storage"
w 20
me_online "the extended pattern provider is online at ME_PORT" $ME_PORT
me_online "the crafting storage beside it is online" 26 100 3
same "the provider container has 36 pattern slots and 9 return slots" "$(eae_slots $ME_PORT)" 45
put_pattern "$ME_PORT" 35 "1*minecraft:oak_log" "4*minecraft:oak_planks"
put_pattern "$ME_PORT" 20 "1*minecraft:birch_log" "4*minecraft:birch_planks"
w 10
PROVIDER_DATA=$(ae2say data get block $ME_PORT)
check "slot 35, the last of 36, holds the oak pattern" "$PROVIDER_DATA" 'Slot: 35b, id: "ae2:processing_pattern"'
check "slot 20 holds the birch pattern" "$PROVIDER_DATA" 'Slot: 20b, id: "ae2:processing_pattern"'
oak_plan(){ plan_begin 25 100 3 minecraft:oak_planks 4 >/dev/null; plan_wait 25 100 3 200; }
birch_plan(){ plan_begin 25 100 3 minecraft:birch_planks 4 >/dev/null; plan_wait 25 100 3 200; }
eventually "slot 35's pattern is scanned: the plan for 4 planks misses the oak log" 10 10 "missing=minecraft:oak_log" oak_plan
eventually "slot 20's pattern is scanned: the plan for 4 birch planks misses the birch log" 10 10 "missing=minecraft:birch_log" birch_plan
cmd "setblock 25 101 3 minecraft:chest"
me_insert minecraft:oak_log 4 || no "4 oak logs went into storage" "$(me_iface_items)"
eventually "with a log in storage the plan for 4 planks is complete" 10 10 "simulation=0 used=minecraft:oak_log|0|0|:1" oak_plan
check "the job starts on the one-block CPU" "$(ae2say ae2debug plan 25 100 3 start)" "^started "
eventually "the chest receives the oak log pushed from slot 35's pattern" 20 10 "^minecraft:oak_log x1$" eae_slot 25 101 3 0
cmd "item replace block $ME_PORT container.36 with minecraft:oak_planks 4"
eventually "return slot 36 empties into the network" 20 10 "^empty$" eae_slot $ME_PORT 36
same "the network holds the 4 returned planks" "$(me_count minecraft:oak_planks)" 4
me_insert minecraft:birch_log 1 || no "a birch log went into storage" "$(me_iface_items)"
eventually "the plan for 4 birch planks is complete" 10 10 "simulation=0" birch_plan
check "the first job ended: the one-block CPU takes a second job" "$(ae2say ae2debug plan 25 100 3 start)" "^started "
eventually "slot 20's pattern pushes the birch log to the chest" 20 10 "minecraft:birch_log x1" eae_slot 25 101 3 1
cmd "item replace block $ME_PORT container.36 with minecraft:birch_planks 4"
eventually "the second job's return slot empties" 20 10 "^empty$" eae_slot $ME_PORT 36
same "the network holds the 4 birch planks" "$(me_count minecraft:birch_planks)" 4

section "extendedae: slice 1 extended pattern provider screen"
cmd "gamemode creative"
face 25 100 3 3
c interact 25 100 3 >/dev/null; w 10
check "the provider screen is the extended pattern provider's" "$(eae_title)" "Extended Pattern Provider"
same "the provider menu has 45 container slots" "$(eae_menu_slots)" 45
read -r x0 y0 _ <<< "$(eae_widget 0)"
read -r x35 y35 _ <<< "$(eae_widget 35)"
read -r x44 y44 _ <<< "$(eae_widget 44)"
same "pattern slot 35 is 8 columns and 3 rows from slot 0" "$((x35 - x0)) $((y35 - y0))" "144 54"
same "return slot 44 is 8 columns and 85 pixels below slot 0" "$((x44 - x0)) $((y44 - y0))" "144 85"
shot ex-pattern-provider
c close >/dev/null; w 3

section "extendedae: slice 1 extended interface joins the network and stocks 36 slots"
cmd "setblock 24 100 3 extendedae:ex_interface"
w 20
me_online "the extended interface is online beside the provider" 24 100 3
cmd "item replace entity @s hotbar.7 with minecraft:cobblestone 64"
cmd "item replace entity @s hotbar.6 with minecraft:dirt 64"
w 3
face 24 100 3 3
c interact 24 100 3 >/dev/null; w 10
check "the interface screen is the extended interface's" "$(eae_title)" "Extended Interface"
same "the interface menu has 36 storage slots and one upgrade slot" "$(eae_menu_slots)" 37
read -r SX SY _ <<< "$(eae_widget 0)"
OX=$((SX - 8)); OY=$((SY - 71))
PAGE_BTN_X=$((OX - 10)); PAGE_BTN_Y=$((OY + 36))
c click-slot 7 >/dev/null; w 2; c click-at "$((SX + 8))" "$((SY - 10))" >/dev/null; w 2; c click-slot 7 >/dev/null; w 3
same "on page 1 slot 0 is drawn at its storage cell" "$(eae_widget 0 | cut -d' ' -f1-2)" "$SX $SY"
same "on page 1 slot 35 is off screen" "$(eae_widget 35 | cut -d' ' -f1)" "-9821"
c click-at "$PAGE_BTN_X" "$PAGE_BTN_Y" >/dev/null; w 5
same "page 2 puts storage slot 18 where slot 0 was" "$(eae_widget 18 | cut -d' ' -f1-2)" "$SX $SY"
same "page 2 puts storage slot 35 in the last cell" "$(eae_widget 35 | cut -d' ' -f1-2)" "$((SX + 144)) $((SY + 60))"
same "page 2 moves storage slot 0 off screen" "$(eae_widget 0 | cut -d' ' -f1)" "-9821"
read -r X35 Y35 _ <<< "$(eae_widget 35)"
c click-slot 6 >/dev/null; w 2; c click-at "$((X35 + 8))" "$((Y35 - 10))" >/dev/null; w 2; c click-slot 6 >/dev/null; w 3
c click-at "$((OX + 300))" "$((OY + 230))" >/dev/null; w 3
IFACE_GHOSTS=$(ae2say data get block 24 100 3)
check "config cell 0 holds cobblestone" "$IFACE_GHOSTS" 'ghosts: "minecraft:cobblestone|0|0| 64;'
check "config cell 35 holds dirt" "$IFACE_GHOSTS" ';minecraft:dirt|0|0| 64"'
c close >/dev/null; w 3
me_insert minecraft:cobblestone 64 || no "64 cobblestone went into storage" "$(me_iface_items)"
me_insert minecraft:dirt 64 || no "64 dirt went into storage" "$(me_iface_items)"
w 40
eventually "storage slot 0 stocks 64 cobblestone" 10 10 "^minecraft:cobblestone x64$" eae_slot 24 100 3 0
eventually "storage slot 35 stocks 64 dirt" 10 10 "^minecraft:dirt x64$" eae_slot 24 100 3 35
same "the interface container has 36 storage slots and the card slot" "$(eae_slots 24 100 3)" 37
face 24 100 3 3
c interact 24 100 3 >/dev/null; w 10
c click-at "$PAGE_BTN_X" "$PAGE_BTN_Y" >/dev/null; w 5
c click-at "$((OX + 300))" "$((OY + 230))" >/dev/null; w 3
same "the open menu holds the dirt in storage slot 35" "$(eae_menu_item 35)" "minecraft:dirt"
shot ex-interface-page2
GUI_W=$(eae_gui_width)
read -r WHITE MAGENTA <<< "$(eae_pixels "$EVIDENCE_STEM-ex-interface-page2.png" "$GUI_W" "$((OX - 18))" "$((OY + 28))" "$((OX - 2))" "$((OY + 44))")"
echo "  page button box: $WHITE white pixels, $MAGENTA magenta"
if [ "$WHITE" -gt 20 ] && [ "$MAGENTA" -eq 0 ]; then ok "the previous-page button draws its icon"; else no "the previous-page button draws its icon" "white=$WHITE magenta=$MAGENTA"; fi
read -r WHITE MAGENTA <<< "$(eae_pixels "$EVIDENCE_STEM-ex-interface-page2.png" "$GUI_W" "$OX" "$OY" "$((OX + 176))" "$((OY + 251))")"
same "the interface screen draws no missing-texture pixels" "$MAGENTA" 0
c click-at "$PAGE_BTN_X" "$PAGE_BTN_Y" >/dev/null; w 5
same "turning back puts storage slot 0 on screen again" "$(eae_widget 0 | cut -d' ' -f1-2)" "$SX $SY"
same "turning back hides storage slot 35 again" "$(eae_widget 35 | cut -d' ' -f1)" "-9821"
shot ex-interface-page1
c close >/dev/null; w 3
cmd "item replace block 24 100 3 container.0 with minecraft:air"
cmd "setblock 24 99 3 minecraft:hopper"
eventually "a hopper under the interface pulls dirt from slot 35" 20 10 "minecraft:dirt x" eae_slot 24 99 3 0
cmd "setblock 24 99 3 minecraft:stone"

section "extendedae: slice 1 extended buses attach, join the network and move 8x the AE2 rate"
for x in 26 27 28 29 30; do cmd "setblock $x 100 4 ae2:fluix_glass_cable"; done
for z in 5 7 8 10 11; do cmd "setblock 30 100 $z ae2:fluix_glass_cable"; done
eae_bus_cell 30 100 3 "4=extendedae:ex_export_bus_part"
eae_bus_cell 30 100 6 "4=ae2:export_bus"
eae_bus_cell 30 100 9 "4=extendedae:ex_import_bus_part"
eae_bus_cell 30 100 12 "4=ae2:import_bus"
cmd "setblock 29 100 3 minecraft:chest"
cmd "setblock 29 100 6 minecraft:chest"
cmd "setblock 29 100 9 minecraft:chest"
cmd "setblock 29 100 12 minecraft:chest"
w 30
me_online "the extended export bus is on the network" 30 100 3 4
me_online "the AE2 export bus is on the network" 30 100 6 4
me_online "the extended import bus is on the network" 30 100 9 4
me_online "the AE2 import bus is on the network" 30 100 12 4
check "the extended export bus is the cable bus's west part" "$(ae2say data get block 30 100 3)" 'id: "extendedae:ex_export_bus_part"'
check "the extended import bus is the cable bus's west part" "$(ae2say data get block 30 100 9)" 'id: "extendedae:ex_import_bus_part"'
cmd "item replace entity @s hotbar.7 with minecraft:cobblestone 64"
eae_bus_config 30 100 3 7
eae_bus_config 30 100 6 7
check "the extended export bus is set to cobblestone" "$(ae2say data get block 30 100 3)" 'ghosts: "minecraft:cobblestone|0|0| 1;'
check "the AE2 export bus is set to cobblestone" "$(ae2say data get block 30 100 6)" 'ghosts: "minecraft:cobblestone|0|0| 1;'
for _ in 1 2 3 4 5 6 7 8; do me_insert minecraft:cobblestone 512 || no "512 cobblestone went into storage" "$(me_iface_items)"; done
w 40
EX0=$(eae_count 29 100 3); AE0=$(eae_count 29 100 6)
w 400
EX1=$(eae_count 29 100 3); AE1=$(eae_count 29 100 6)
EX_OUT=$((EX1 - EX0)); AE_OUT=$((AE1 - AE0))
echo "  export over 400 ticks: extended $EX_OUT, AE2 $AE_OUT"
same "the AE2 export bus moves items" "$([ "$AE_OUT" -gt 0 ] && echo yes || echo no)" yes
same "the extended export bus moves 6 to 10 times the AE2 export bus" "$(python3 -c 'import sys; e, a = map(float, sys.argv[1:]); print("yes" if a > 0 and 6 <= e / a <= 10 else "no")' "$EX_OUT" "$AE_OUT")" yes
FULL=$(python3 -c 'print(",".join("{Slot:%db,id:\"minecraft:cobblestone\",count:64}" % i for i in range(27)))')
cmd "data merge block 29 100 9 {Items:[$FULL]}"
cmd "data merge block 29 100 12 {Items:[$FULL]}"
w 40
EXI0=$(eae_count 29 100 9); AEI0=$(eae_count 29 100 12)
w 400
EXI1=$(eae_count 29 100 9); AEI1=$(eae_count 29 100 12)
EX_IN=$((EXI0 - EXI1)); AE_IN=$((AEI0 - AEI1))
echo "  import over 400 ticks: extended $EX_IN, AE2 $AE_IN"
same "the AE2 import bus moves items" "$([ "$AE_IN" -gt 0 ] && echo yes || echo no)" yes
same "the extended import bus moves 6 to 10 times the AE2 import bus" "$(python3 -c 'import sys; e, a = map(float, sys.argv[1:]); print("yes" if a > 0 and 6 <= e / a <= 10 else "no")' "$EX_IN" "$AE_IN")" yes
cmd "item replace entity @s hotbar.6 with minecraft:air"; cmd "item replace entity @s hotbar.7 with minecraft:air"

section "extendedae: slice 1 extended block state persists across kit_relaunch"
kit_relaunch
c tp 28 101 8 >/dev/null; w 100
PROVIDER_DATA=$(ae2say data get block $ME_PORT)
check "after the restart the provider still lists the pattern in slot 35" "$PROVIDER_DATA" 'Slot: 35b, id: "ae2:processing_pattern"'
check "after the restart the provider still lists the pattern in slot 20" "$PROVIDER_DATA" 'Slot: 20b, id: "ae2:processing_pattern"'
check "after the restart the provider is still the extended block" "$PROVIDER_DATA" 'id: "ae2:ex_pattern_provider"'
IFACE_GHOSTS=$(ae2say data get block 24 100 3)
check "after the restart interface config cell 35 still shows dirt" "$IFACE_GHOSTS" ';minecraft:dirt|0|0| 64"'
check "after the restart interface config cell 0 still shows cobblestone" "$IFACE_GHOSTS" 'ghosts: "minecraft:cobblestone|0|0| 64;'
check "after the restart the extended export bus id is unchanged" "$(ae2say data get block 30 100 3)" 'id: "extendedae:ex_export_bus_part"'
check "after the restart the AE2 export bus id is unchanged" "$(ae2say data get block 30 100 6)" 'id: "ae2:export_bus"'
check "after the restart the extended import bus id is unchanged" "$(ae2say data get block 30 100 9)" 'id: "extendedae:ex_import_bus_part"'
check "after the restart the AE2 import bus id is unchanged" "$(ae2say data get block 30 100 12)" 'id: "ae2:import_bus"'
check "after the restart the extended export bus keeps its cobblestone filter" "$(ae2say data get block 30 100 3)" 'ghosts: "minecraft:cobblestone|0|0| 1;'
me_online "after the restart the provider is back on the network" $ME_PORT
me_online "after the restart the extended interface is back on the network" 24 100 3
me_online "after the restart the extended export bus is back on the network" 30 100 3 4

section "extendedae: slice 2 infinity cells (water and cobblestone records) in the drive"
cmd "gamemode creative"
c tp 28 101 8 >/dev/null; w 5
cmd "item replace block $ME_DRIVE container.0 with ae2:item_storage_cell_1k"
cmd "setblock 29 100 3 minecraft:air"; cmd "setblock 29 100 3 minecraft:chest"
w 20
me_insert minecraft:cobblestone 64 || no "64 cobblestone went into storage" "$(me_iface_items)"
c save >/dev/null; w 20
same "control: with no infinity cell the 1k cell takes the cobblestone (its look turns to not empty)" "$(eae_cell_look 0)" "1k_item_cell:2"
cmd "item replace block $ME_DRIVE container.0 with ae2:item_storage_cell_1k"
cmd "item replace block $ME_DRIVE container.1 with extendedae:infinity_cell[minecraft:custom_data={record:\"minecraft:cobblestone|0|0|\"}]"
cmd "item replace block $ME_DRIVE container.2 with extendedae:infinity_cell"
w 30
same "the fresh 1k cell is empty" "$(eae_cell_look 0)" "1k_item_cell:1"
same "the cobblestone infinity cell draws the addon's drive sprite" "$(eae_cell_look 1)" "extendedae:block/drive/infinity_cell:2"
same "the water infinity cell (no record) draws the addon's drive sprite" "$(eae_cell_look 2)" "extendedae:block/drive/infinity_cell:2"
DRIVE_DATA=$(ae2say data get block $ME_DRIVE)
check "the cobblestone cell keeps its record on the stack" "$DRIVE_DATA" 'record: "minecraft:cobblestone|0|0|"'
same "the network lists the cobblestone the cell holds (a full stack read)" "$(me_count minecraft:cobblestone)" 64
me_insert minecraft:cobblestone 64 || no "64 more cobblestone went into storage" "$(me_iface_items)"
c save >/dev/null; w 20
same "the insert voided into the infinity cell: the 1k cell stays empty" "$(eae_cell_look 0)" "1k_item_cell:1"
CHEST0=$(eae_count 29 100 3); w 200; CHEST1=$(eae_count 29 100 3)
echo "  the export bus chest held $CHEST0, then $CHEST1 cobblestone after 200 ticks"
same "the export bus keeps pulling cobblestone out of the infinity cell (64+ in the chest, and growing)" "$([ "$CHEST1" -ge 64 ] && [ "$CHEST1" -gt "$CHEST0" ] && echo yes || echo no)" yes
same "the network still has a full stack of cobblestone after the exports" "$(me_count minecraft:cobblestone)" 64
eae_from_north 26 100 0
shot eae2-drive
GUI_W=$(eae_gui_width)
read -r WHITE MAGENTA <<< "$(eae_pixels "$EVIDENCE_STEM-eae2-drive.png" "$GUI_W" 232 120 298 178)"
same "the drive front draws no missing-texture pixels" "$MAGENTA" 0
eae_from_north 25 100 0
c interact 25 100 0 >/dev/null; w 15
shot eae2-netstat-with
USE_WITH=$(eae_crop_hash "$EVIDENCE_STEM-eae2-netstat-with.png" "$GUI_W" 175 190 340 220)
c close >/dev/null; w 3
cmd "item replace block $ME_DRIVE container.1 with minecraft:air"
cmd "item replace block $ME_DRIVE container.2 with minecraft:air"
w 60
eae_from_north 25 100 0
c interact 25 100 0 >/dev/null; w 15
shot eae2-netstat-without
USE_WITHOUT=$(eae_crop_hash "$EVIDENCE_STEM-eae2-netstat-without.png" "$GUI_W" 175 190 340 220)
c close >/dev/null; w 3
echo "  usage row hashes: with $USE_WITH, without $USE_WITHOUT"
if [ "$USE_WITH" != "$USE_WITHOUT" ]; then ok "the network status usage row changes when the two infinity cells (8 AE/t each) leave"; else no "the network status usage row changes when the two infinity cells leave" "$USE_WITH"; fi
cmd "item replace block $ME_DRIVE container.1 with extendedae:infinity_cell[minecraft:custom_data={record:\"minecraft:cobblestone|0|0|\"}]"
cmd "item replace block $ME_DRIVE container.2 with extendedae:infinity_cell"
w 20

section "extendedae: slice 2 extended pattern access terminal on a cable bus"
eae_bus_cell 26 100 2 "1=extendedae:ex_pattern_access_part"
eae_bus_cell 27 100 2 "1=ae2:pattern_access_terminal"
cmd "setblock 27 100 3 minecraft:air"
w 30
me_online "the ex pattern access terminal part is on the network" 26 100 2 1
me_online "the AE2 pattern access terminal part is on the network" 27 100 2 1
check "the cable bus holds the ex terminal part" "$(ae2say data get block 26 100 2)" 'id: "extendedae:ex_pattern_access_part"'
eae_open_up 26 100 2
same "the cable bus opens a container screen" "$(c screen | python3 -c 'import json, sys; print(json.load(sys.stdin)["screen"])')" container
read -r OX OY ROWS <<< "$(eae_pat_geom ex)"
echo "  ex screen origin $OX $OY, $ROWS lines"
if [ -n "$OX" ]; then ok "the ex terminal screen is 209 wide (inventory slots at left 22, solved from the widgets)"; else no "the ex terminal screen is 209 wide" "$(c ui | head -c 300)"; fi
GUI_W=$(eae_gui_width)
# Scroll the rows to the bottom (5 steps is more than any listing here needs) or top.
eae_pat_scroll(){ local i; for i in 1 2 3 4 5; do c scroll-at "$((OX + 100))" "$((OY + 90))" "$1" >/dev/null; done; w 2; }
# LINE COL: the GUI point of a slot of the open ex terminal.
eae_ex_slot(){ echo "$((OX + 22 + 18 * $2)) $((OY + 52 + 18 * $1))"; }
# SHOT LINE COL: "look ink" of that ex terminal slot.
eae_ex_look(){ eae_slot_look "$1" "$GUI_W" $(eae_ex_slot "$2" "$3"); }
eae_pat_scroll -1
L20=$(eae_line 18 "$ROWS"); L35=$(eae_line 27 "$ROWS")
shot eae2-ex-terminal
read -r _ INK20 <<< "$(eae_ex_look "$EVIDENCE_STEM-eae2-ex-terminal.png" "$L20" 2)"
read -r _ INK35 <<< "$(eae_ex_look "$EVIDENCE_STEM-eae2-ex-terminal.png" "$L35" 8)"
read -r _ INK0 <<< "$(eae_ex_look "$EVIDENCE_STEM-eae2-ex-terminal.png" "$L35" 0)"
if [ "$INK20" -gt 40 ] && [ "$INK35" -gt 40 ] && [ "$INK0" -lt 5 ]; then ok "the provider's 4 slot rows are listed: slot 20 (row 3) and slot 35 (row 4, last column) draw patterns, an empty slot does not"; else no "slot 20 and 35 patterns are drawn on the 36-slot provider's rows" "ink20=$INK20 ink35=$INK35 ink0=$INK0 rows=$ROWS"; fi
OUTBOX="$((OX + 40)) $((OY + 30))"; INBOX="$((OX + 40)) $((OY + 43))"
eae_clear(){ c click-at $OUTBOX right >/dev/null; c click-at $INBOX right >/dev/null; w 3; }
# NAME EXPECT20 EXPECT35: the search's tints of slot 20 and slot 35 at the bottom of the list.
eae_tints(){
  local l20 l35
  eae_pat_scroll -1; shot "$1" >/dev/null
  l20=$(eae_ex_look "$EVIDENCE_STEM-$1.png" "$L20" 2 | cut -d' ' -f1); l35=$(eae_ex_look "$EVIDENCE_STEM-$1.png" "$L35" 8 | cut -d' ' -f1)
  same "$2" "$l20 $l35" "$3 $4"
}
eae_clear
c click-at $OUTBOX >/dev/null; c type oak >/dev/null; w 3
eae_tints eae2-search-oak "search_out 'oak': only the oak pattern's slot (35) is green, the birch one is dimmed" dim green
c click-at $INBOX >/dev/null; c type log >/dev/null; w 3
eae_tints eae2-search-oak-log "adding search_in 'log' keeps it" dim green
eae_clear
c click-at $INBOX >/dev/null; c type birch >/dev/null; w 3
eae_tints eae2-search-in-birch "search_in 'birch' alone: only the birch pattern's slot (20) is green" green dim
c click-at $OUTBOX >/dev/null; c type oak >/dev/null; w 3
eae_tints eae2-search-oak-birch "oak outputs with birch inputs match no pattern: nothing is drawn" plain plain
eae_clear
c click-at $OUTBOX >/dev/null; c type zzz >/dev/null; w 3
eae_tints eae2-search-zzz "search_out 'zzz' lists nothing" plain plain
eae_clear
eae_tints eae2-search-cleared "right-click clears both boxes and lists the provider again" plain plain
read -r _ INK35 <<< "$(eae_ex_look "$EVIDENCE_STEM-eae2-search-cleared.png" "$L35" 8)"
if [ "$INK35" -gt 40 ]; then ok "with the searches cleared slot 35's pattern is drawn again"; else no "with the searches cleared slot 35's pattern is drawn again" "ink=$INK35"; fi
S35=$(eae_ex_slot "$L35" 8)
c click-at $S35 >/dev/null; w 5
check "clicking slot 35 picks its pattern up (the cursor holds it)" "$(c menu)" '"carried":{[^}]*"item":"ae2:processing_pattern"'
nocheck "the provider's slot 35 is empty after the pickup" "$(ae2say data get block $ME_PORT)" 'Slot: 35b'
c click-at $S35 >/dev/null; w 5
check "clicking slot 35 again puts it back into the provider" "$(ae2say data get block $ME_PORT)" 'Slot: 35b, id: "ae2:processing_pattern"'
cmd "item replace entity @s hotbar.0 with ae2:processing_pattern 1"; w 3
c click-slot 0 >/dev/null; w 3
c click-at $(eae_ex_slot "$L35" 7) >/dev/null; w 5
check "an encoded pattern dropped on an empty slot of row 4 goes into the provider" "$(ae2say data get block $ME_PORT)" 'Slot: 34b'
cmd "item replace block $ME_PORT container.34 with minecraft:air"; cmd "item replace entity @s hotbar.0 with minecraft:air"; w 5
eae_pat_scroll 1
c click-at "$((OX + 12))" "$((OY + 52 + 18 + 8))" >/dev/null; w 3
check "the highlight button puts the position on the action bar" "$(c messages 3)" '"actionbar":"The pattern provider is now highlighted at: \[25, 100, 3\]'
c close >/dev/null; w 3
c look-at block $ME_PORT >/dev/null; w 2
RED=0
for i in 1 2 3 4 5 6; do shot eae2-highlight >/dev/null; r=$(eae_red "$EVIDENCE_STEM-eae2-highlight.png"); [ "$r" -gt "$RED" ] && RED=$r; w 6; done
echo "  most red pixels in a blinking frame: $RED"
if [ "$RED" -gt 500 ]; then ok "the highlight draws a red box around the provider in the world"; else no "the highlight draws a red box around the provider in the world" "red=$RED"; fi

section "extendedae: slice 2 AE2's access terminal lists all 36 slots (F-5 fix)"
eae_open_up 27 100 2
read -r AX AY AROWS <<< "$(eae_pat_geom ae2)"
echo "  ae2 screen origin $AX $AY, $AROWS lines"
if [ -n "$AX" ]; then ok "AE2's access terminal screen is open (195 wide, inventory at left 8)"; else no "AE2's access terminal screen is open" "$(c screen | head -c 300)"; fi
for _ in 1 2 3 4 5; do c scroll-at "$((AX + 90))" "$((AY + 90))" -1 >/dev/null; done; w 2
A20=$(eae_line 18 "$AROWS"); A35=$(eae_line 27 "$AROWS")
shot eae2-ae2-terminal
read -r _ INK20 <<< "$(eae_slot_look "$EVIDENCE_STEM-eae2-ae2-terminal.png" "$GUI_W" "$((AX + 8 + 18 * 2))" "$((AY + 18 + 18 * A20))")"
read -r _ INK35 <<< "$(eae_slot_look "$EVIDENCE_STEM-eae2-ae2-terminal.png" "$GUI_W" "$((AX + 8 + 18 * 8))" "$((AY + 18 + 18 * A35))")"
if [ "$INK20" -gt 40 ] && [ "$INK35" -gt 40 ]; then ok "AE2's terminal draws slot 20 and slot 35 of the 36-slot provider"; else no "AE2's terminal draws slot 20 and slot 35 of the 36-slot provider" "ink20=$INK20 ink35=$INK35"; fi
c click-at "$((AX + 8 + 18 * 8 + 8))" "$((AY + 18 + 18 * A35 + 8))" >/dev/null; w 5
nocheck "a click on AE2's slot 35 takes the pattern out of the provider" "$(ae2say data get block $ME_PORT)" 'Slot: 35b'
c click-at "$((AX + 8 + 18 * 8 + 8))" "$((AY + 18 + 18 * A35 + 8))" >/dev/null; w 5
check "and a second click puts it back" "$(ae2say data get block $ME_PORT)" 'Slot: 35b, id: "ae2:processing_pattern"'
c close >/dev/null; w 3

section "extendedae: slice 2 extended pattern access terminal as a flat block"
cmd "setblock 24 100 2 extendedae:ex_pattern_access_part[facing=west]"
w 40
me_online "the flat ex terminal joins the network" 24 100 2
c tp 22.5 101 2.5 >/dev/null; w 5
c look-at block 24 100 2 >/dev/null; w 3
c interact 24 100 2 >/dev/null; w 15
FLAT_SCREEN=$(c screen | python3 -c 'import json, sys; print(json.load(sys.stdin)["screen"])')
same "using the flat ex terminal opens its screen" "$FLAT_SCREEN" container
if [ "$FLAT_SCREEN" = container ]; then
  read -r FX FY FROWS <<< "$(eae_pat_geom ex)"
  if [ -n "$FX" ]; then ok "the flat ex terminal screen is the 209 wide ex screen"; else no "the flat ex terminal screen is the 209 wide ex screen" "$(c screen | head -c 200)"; fi
fi
c close >/dev/null; w 3
cmd "setblock 24 100 2 minecraft:air"

section "extendedae: slice 2 in-place upgrade items (survival, sneak-use)"
cmd "setblock 21 100 9 ae2:pattern_provider"
put_pattern "21 100 9" 3 "1*minecraft:oak_log" "4*minecraft:oak_planks"
cmd "data merge block 21 100 9 {blocking:1b,priority:7}"
cmd "setblock 20 100 12 ae2:interface"
cmd 'data merge block 20 100 12 {ghosts:"minecraft:cobblestone|0|0| 64;;;;;;;;"}'
eae_bus_cell 22 100 6 "4=ae2:export_bus"
cmd 'data merge block 22 100 6 {p4:{nbt:{ghosts:"minecraft:cobblestone|0|0| 1;;;;;;;;"}}}'
cmd 'data merge block 22 100 6 {Items:[{Slot:72b,id:"ae2:speed_card",count:1}]}'
eae_bus_cell 22 100 4 "4=ae2:import_bus"
eae_bus_cell 22 100 13 "1=ae2:pattern_access_terminal"
eae_bus_cell 22 100 2 "1=merequester:requester_terminal"
eae_bus_cell 22 100 0 "4=ae2:cable_pattern_provider"
w 10
c tp 23 100 8 >/dev/null; w 10
cmd "gamemode survival"
HOLD(){ cmd "item replace entity @s hotbar.0 with $1 $2"; w 3; c select 1 >/dev/null; }
# ITEM X Y Z: sneak-use ITEM on the block's face from the south, standing on the pad.
eae_sneak_block(){ eae_stand "$2.5" 100 "$(($4 + 2)).5"; c look-at block "$2" "$3" "$4" >/dev/null; w 3; c interact "$2" "$3" "$4" --sneak >/dev/null; w 8; }

HOLD extendedae:pattern_provider_upgrade 3
eae_sneak_block x 21 100 9
PROV=$(ae2say data get block 21 100 9)
check "pattern_provider_upgrade turns the AE2 provider into the extended one" "$PROV" 'id: "ae2:ex_pattern_provider"'
check "the pattern in slot 3 is kept" "$PROV" 'Slot: 3b, id: "ae2:processing_pattern"'
check "blocking mode is kept" "$PROV" 'blocking: 1b'
check "the priority is kept" "$PROV" 'priority: 7'
same "one upgrade is used up in survival" "$(eae_have extendedae:pattern_provider_upgrade)" 2
check "the world block is the extended pattern provider" "$(c block 21 100 9)" 'extendedae:ex_pattern_provider'

HOLD extendedae:interface_upgrade 3
eae_sneak_block x 20 100 12
IFACE=$(ae2say data get block 20 100 12)
check "interface_upgrade turns the AE2 interface into the extended one" "$IFACE" 'id: "ae2:ex_interface"'
check "the config cell is kept" "$IFACE" 'ghosts: "minecraft:cobblestone|0|0| 64;'
same "one interface upgrade is used up" "$(eae_have extendedae:interface_upgrade)" 2

HOLD extendedae:io_bus_upgrade 3
eae_sneak_west 22 100 6
BUS=$(ae2say data get block 22 100 6)
check "io_bus_upgrade turns the cable bus's AE2 export bus part into the extended one" "$BUS" 'p4: {.*id: "extendedae:ex_export_bus_part"'
check "the export bus filter is kept" "$BUS" 'ghosts: "minecraft:cobblestone|0|0| 1;'
check "the speed card in its slot is kept" "$BUS" 'id: "ae2:speed_card"'
same "one io bus upgrade is used up" "$(eae_have extendedae:io_bus_upgrade)" 2
eae_sneak_west 22 100 4
check "io_bus_upgrade turns an import bus part into the extended import bus" "$(ae2say data get block 22 100 4)" 'id: "extendedae:ex_import_bus_part"'
same "a second io bus upgrade is used up" "$(eae_have extendedae:io_bus_upgrade)" 1

HOLD extendedae:pattern_terminal_upgrade 3
eae_sneak_up 22 100 13
check "pattern_terminal_upgrade turns an AE2 terminal part into the ex terminal part" "$(ae2say data get block 22 100 13)" 'p1: {.*id: "extendedae:ex_pattern_access_part"'
same "one terminal upgrade is used up" "$(eae_have extendedae:pattern_terminal_upgrade)" 2
eae_sneak_up 22 100 2
check "the ME requester terminal part is left alone" "$(ae2say data get block 22 100 2)" 'id: "merequester:requester_terminal"'
same "and the upgrade item is kept" "$(eae_have extendedae:pattern_terminal_upgrade)" 2

HOLD extendedae:pattern_provider_upgrade 2
eae_sneak_west 22 100 0
check "sneak-use on a cable pattern provider part does nothing" "$(ae2say data get block 22 100 0)" 'id: "ae2:cable_pattern_provider"'
same "and keeps the upgrade item" "$(eae_have extendedae:pattern_provider_upgrade)" 2
eae_bus_cell 22 100 8 "4=ae2:export_bus"
HOLD extendedae:io_bus_upgrade 2
c tp 20.5 100 8.5 >/dev/null; w 5; c look-at 22.1 100.5 8.5 >/dev/null; w 3
c interact 22 100 8 >/dev/null; w 8; c close >/dev/null; w 3
check "without sneaking the upgrade does nothing to the bus" "$(ae2say data get block 22 100 8)" 'id: "ae2:export_bus"'
same "and the item is kept" "$(eae_have extendedae:io_bus_upgrade)" 2
cmd "item replace entity @s hotbar.0 with minecraft:air"
cmd "gamemode creative"
c tp 28 101 8 >/dev/null; w 10

section "extendedae: slice 2 state persists across kit_relaunch"
cmd "item replace block $ME_DRIVE container.0 with ae2:item_storage_cell_1k"
w 10
kit_relaunch
c tp 28 101 8 >/dev/null; w 100
me_online "after the restart the drive is back on the network" $ME_DRIVE
same "after the restart the cobblestone infinity cell still draws its sprite" "$(eae_cell_look 1)" "extendedae:block/drive/infinity_cell:2"
same "after the restart the water infinity cell still draws its sprite" "$(eae_cell_look 2)" "extendedae:block/drive/infinity_cell:2"
check "after the restart the cobblestone cell keeps its record" "$(ae2say data get block $ME_DRIVE)" 'record: "minecraft:cobblestone|0|0|"'
eventually "after the restart the network still supplies cobblestone" 20 10 "^64$" me_count minecraft:cobblestone
check "after the restart the upgraded provider keeps its id" "$(ae2say data get block 21 100 9)" 'id: "ae2:ex_pattern_provider"'
check "after the restart the upgraded provider keeps blocking mode" "$(ae2say data get block 21 100 9)" 'blocking: 1b'
check "after the restart the upgraded provider keeps slot 3" "$(ae2say data get block 21 100 9)" 'Slot: 3b'
check "after the restart the upgraded interface keeps its id" "$(ae2say data get block 20 100 12)" 'id: "ae2:ex_interface"'
check "after the restart the upgraded export bus part keeps its id" "$(ae2say data get block 22 100 6)" 'id: "extendedae:ex_export_bus_part"'
check "after the restart the ex terminal part is still on its cable bus" "$(ae2say data get block 26 100 2)" 'id: "extendedae:ex_pattern_access_part"'
me_online "after the restart the ex terminal part is back on the network" 26 100 2 1

section "extendedae: slice 3a fixture: a fresh network with a smart cable trunk and nine cable bus cells"
# Row A (z 25): tag storage 26, mod storage 29, precise storage 32, tag export 35, mod export 38. Row B (z 23): precise export 29, threshold export 32, emitter 35, plane 38. Each part is on the west side; its chest (or lamp, or air) is at x-1.
E3_TAG_ST="26 25"; E3_MOD_ST="29 25"; E3_PRE_ST="32 25"; E3_TAG_EX="35 25"; E3_MOD_EX="38 25"
E3_PRE_EX="29 23"; E3_THR_EX="32 23"; E3_EMIT="35 23"; E3_PLANE="38 23"
pad 20 15 40 45 100
c tp 28 101 28 >/dev/null; w 20
me_network 24 100 20
for z in 21 22 23; do cmd "setblock 25 100 $z ae2:fluix_smart_cable"; done
for x in $(seq 25 38); do cmd "setblock $x 100 24 ae2:fluix_smart_cable"; done
EAE_CABLE=ae2:fluix_smart_cable
me_online "the slice 3a fixture controller is online" $ME_CONTROLLER
E3_DIRT=$(python3 -c 'print(",".join("{Slot:%db,id:\"minecraft:dirt\",count:64}" % i for i in range(27)))')
# X Z: an empty chest west of the cell at X Z.
e3_chest(){ cmd "setblock $(($1 - 1)) 100 $2 minecraft:air"; cmd "setblock $(($1 - 1)) 100 $2 minecraft:chest"; }
# X Z: that chest full of dirt, so nothing else goes in and the network lists none of what it held.
e3_park(){ e3_chest "$@"; cmd "data merge block $(($1 - 1)) 100 $2 {Items:[$E3_DIRT]}"; }
# X Z PART: a cable bus cell with the part on its west side and an empty chest beside it.
e3_cell(){ eae_bus_cell "$1" 100 "$2" "4=extendedae:$3"; e3_chest "$1" "$2"; w 15; }
# X Z: the item names in the chest west of the cell.
e3_items(){ c container "$(($1 - 1))" 100 "$2" | python3 -c 'import json, sys; print(" ".join(sorted({s["item"] for s in json.load(sys.stdin).get("slots", []) if s})))'; }
# X Z: the cell's block data.
e3_data(){ ae2say data get block "$1" 100 "$2"; }
# X Z [up]: opens the cell's west part from the east (aim 100.74 clears the cable core); "up" opens its up part from above.
e3_open(){
  if [ "${3:-}" = up ]; then eae_open_up "$1" 100 "$2"; return; fi
  c tp "$(($1 + 1)).5" 100 "$2.5" >/dev/null; w 5; c look-at "$1.19" 100.74 "$2.5" >/dev/null; w 3; c interact "$1" 100 "$2" >/dev/null; w 10
}
# HEIGHT: "ox oy" of the open part screen, from the first inventory slot (inventory x 8, y HEIGHT - 82).
e3_origin(){
  c ui | python3 -c '
import json, sys
w = next((w for w in json.load(sys.stdin)["widgets"] if w["id"] == "slot-9"), None)
print(int(w["bounds"][0] - 8), int(w["bounds"][1] - (float(sys.argv[1]) - 82))) if w else print()' "$1"
}
# SLOT1 SLOT2: "yes" when the open menu has exactly the part's card slots (100072...) and nothing else.
e3_cards(){ c screen | python3 -c '
import json, sys
print(" ".join(str(s["slot"] - 100000) for s in json.load(sys.stdin)["slots"] if s["slot"] >= 100000))'; }
# X Z HEIGHT CX CY TEXT [clear]: opens the cell's text screen, clicks the box at CX CY (from the screen corner), types, presses Enter and closes.
e3_text(){
  local ox oy
  e3_open "$1" "$2"; read -r ox oy <<< "$(e3_origin "$3")"
  [ -n "$ox" ] || { no "the text screen of $1 $2 opened" "$(c screen | head -c 300)"; c close >/dev/null; return 1; }
  if [ "${7:-}" = clear ]; then c click-at "$((ox + $4))" "$((oy + $5))" right >/dev/null; w 2; else c click-at "$((ox + $4))" "$((oy + $5))" >/dev/null; w 2; fi
  if [ -n "$6" ]; then c type "$6" >/dev/null; w 3; fi
  c key enter tap >/dev/null; w 6
  c close >/dev/null; w 5
}
# X Z HEIGHT CX CY HOTBAR ITEM N [Y]: sets the config cell at CX CY (from the screen corner) from a stack of N ITEM held in the cursor.
e3_ghost(){
  local ox oy
  cmd "item replace entity @s hotbar.$6 with $7 $8"; w 3
  e3_open "$1" "$2" "${9:-}"; read -r ox oy <<< "$(e3_origin "$3")"
  [ -n "$ox" ] || { no "the screen of $1 $2 opened for a config cell" "$(c screen | head -c 300)"; c close >/dev/null; return 1; }
  c click-slot "$6" >/dev/null; w 2; c click-at "$((ox + $4))" "$((oy + $5))" >/dev/null; w 2; c click-slot "$6" >/dev/null; w 3
  c close >/dev/null; w 3
  cmd "item replace entity @s hotbar.$6 with minecraft:air"
}
# X Z HEIGHT BX BY [N] [right]: opens the screen and presses the toolbar button at BX BY (from the screen corner) N times, 6 ticks apart.
e3_press(){
  local ox oy i
  e3_open "$1" "$2" "${8:-}"; read -r ox oy <<< "$(e3_origin "$3")"
  [ -n "$ox" ] || { no "the screen of $1 $2 opened for a button" "$(c screen | head -c 300)"; c close >/dev/null; return 1; }
  for i in $(seq 1 "${6:-1}"); do c click-at "$((ox + $4))" "$((oy + $5))" ${7:+$7} >/dev/null; w 6; done
  c close >/dev/null; w 5
}
# An empty 64k cell in the drive: the network holds nothing until the next inserts.
e3_reset(){ cmd "item replace block $ME_DRIVE container.0 with ae2:item_storage_cell_64k"; w 20; }
# X Z N: waits for the cell's chest to hold at least N items, 20 ticks at a time for up to 1200 ticks; prints the total.
e3_wait_chest(){ local n i; for i in $(seq 1 60); do n=$(eae_count "$(($1 - 1))" 100 "$2"); [ "$n" -ge "$3" ] && break; w 20; done; echo "$n"; }
# X Z Y: the block state of the block west of the cell.
e3_front(){ c block "$(($1 - 1))" 100 "$2" | python3 -c 'import json, sys; print(json.load(sys.stdin)["state"])'; }
# CARD N X Z: N copies of an ae2 card in the cell's first card slots (part slot 72 is the west part's first).
e3_cards_put(){
  local card=$1 n=$2 items="" i
  for i in $(seq 0 $((n - 1))); do items="$items{Slot:$((72 + i))b,id:\"$card\",count:1},"; done
  cmd "data merge block $3 100 $4 {Items:[${items%,}]}"; w 5
}

section "extendedae: slice 3a tag storage bus: whitelist, blacklist and wildcard written by the screen"
e3_reset
e3_cell $E3_TAG_ST tag_storage_bus
me_online "the tag storage bus is on the network" 26 100 25 4
check "the cable bus holds the tag storage bus on its west side" "$(e3_data $E3_TAG_ST)" 'id: "extendedae:tag_storage_bus"'
e3_open $E3_TAG_ST
same "the tag storage bus menu has 2 card slots, 72 and 73" "$(e3_cards)" "72 73"
read -r TOX TOY _ <<< "$(e3_origin 207)"
same "the tag storage screen is 207 high (the inventory sits 125 below its top)" "$TOY" 46
shot eae3-tag-storage
c close >/dev/null; w 3
e3_text $E3_TAG_ST 207 88 39 "c:ingots"
check "the whitelist box wrote x:oreExp c:ingots" "$(e3_data $E3_TAG_ST)" 'x:oreExp": "c:ingots"'
me_insert minecraft:iron_ingot 16 || no "16 iron went into storage" "$(me_iface_items)"
eventually "the whitelisted iron ingots land in the bus's chest" 20 10 "^16$" eae_count 25 100 25
me_insert minecraft:cobblestone 16 || no "16 cobblestone went into storage" "$(me_iface_items)"
w 20
same "cobblestone is not whitelisted, so the chest still holds 16" "$(eae_count 25 100 25)" 16
e3_text $E3_TAG_ST 207 88 79 "c:ingots/gold"
check "the blacklist box wrote x:oreExp2 c:ingots/gold" "$(e3_data $E3_TAG_ST)" 'x:oreExp2": "c:ingots/gold"'
me_insert minecraft:gold_ingot 16 || no "16 gold went into storage" "$(me_iface_items)"
w 20
same "blacklisted gold stays out of the chest" "$(eae_count 25 100 25)" 16
me_insert minecraft:iron_ingot 16 || no "16 more iron went into storage" "$(me_iface_items)"
eventually "iron still passes with gold blacklisted" 20 10 "^32$" eae_count 25 100 25
e3_text $E3_TAG_ST 207 88 39 "c:ingots/*" clear
e3_text $E3_TAG_ST 207 88 79 "" clear
TAG_DATA=$(e3_data $E3_TAG_ST)
check "the wildcard whitelist is saved" "$TAG_DATA" 'x:oreExp": "c:ingots/\*"'
nocheck "the cleared blacklist is empty" "$TAG_DATA" 'x:oreExp2": "c:ingots/gold"'
me_insert minecraft:iron_ingot 16 || no "16 iron went into storage for the wildcard" "$(me_iface_items)"
eventually "the wildcard c:ingots/* passes iron" 20 10 "^48$" eae_count 25 100 25
me_insert minecraft:cobblestone 16 || no "16 cobblestone went into storage" "$(me_iface_items)"
w 20
same "the wildcard keeps cobblestone out" "$(eae_count 25 100 25)" 48
e3_reset
same "the network lists the chest's 48 whitelisted iron" "$(me_count minecraft:iron_ingot)" 48
e3_cards_put ae2:inverter_card 1 $E3_TAG_ST
w 20
same "with an inverter card in slot 72 that iron is no longer listed" "$(me_count minecraft:iron_ingot)" 0
e3_cards_put ae2:air 0 $E3_TAG_ST
e3_park $E3_TAG_ST

section "extendedae: slice 3a mod storage bus: modid"
e3_reset
e3_cell $E3_MOD_ST mod_storage_bus
me_online "the mod storage bus is on the network" 29 100 25 4
e3_open $E3_MOD_ST
same "the mod storage bus menu has 2 card slots" "$(e3_cards)" "72 73"
read -r MOX MOY _ <<< "$(e3_origin 142)"
same "the mod storage screen is 142 high" "$MOY" 79
shot eae3-mod-storage
c close >/dev/null; w 3
e3_text $E3_MOD_ST 142 68 33 "ae2"
check "the modid box wrote x:modid ae2" "$(e3_data $E3_MOD_ST)" 'x:modid": "ae2"'
me_insert ae2:certus_quartz_crystal 16 || no "16 certus quartz went into storage" "$(me_iface_items)"
eventually "an ae2 item goes into the mod bus's chest" 20 10 "^16$" eae_count 28 100 25
me_insert minecraft:cobblestone 16 || no "16 cobblestone went into storage" "$(me_iface_items)"
me_insert minecraft:iron_ingot 16 || no "16 iron went into storage" "$(me_iface_items)"
w 20
same "minecraft items stay out of the chest" "$(eae_count 28 100 25)" 16
e3_park $E3_MOD_ST

section "extendedae: slice 3a precise storage bus: config amount and the storage modes"
e3_reset
e3_cell $E3_PRE_ST precise_storage_bus
me_online "the precise storage bus is on the network" 32 100 25 4
e3_open $E3_PRE_ST
same "the precise storage bus menu has 4 card slots" "$(e3_cards)" "72 73 74 75"
read -r POX POY _ <<< "$(e3_origin 256)"
same "the precise storage screen is 256 high" "$POY" 22
shot eae3-precise-storage
c close >/dev/null; w 3
e3_ghost $E3_PRE_ST 256 16 42 7 minecraft:iron_ingot 10
check "config cell 0 holds iron with amount 10" "$(e3_data $E3_PRE_ST)" 'ghosts: "minecraft:iron_ingot|0|0| 10;'
me_insert minecraft:iron_ingot 64 || no "64 iron went into storage" "$(me_iface_items)"
eventually "the precise bus's chest takes exactly the 10 configured" 20 10 "^10$" eae_count 31 100 25
same "the other 54 iron are in storage, so the network lists all 64" "$(me_count minecraft:iron_ingot)" 64
e3_reset
same "storage mode DEFAULT lists the chest's 10 iron" "$(me_count minecraft:iron_ingot)" 10
e3_press $E3_PRE_ST 256 -12 116 2
check "two presses of the mode button set x:storageMode 2 (GREATER)" "$(e3_data $E3_PRE_ST)" 'x:storageMode": "2"'
same "GREATER with 10 stored and the threshold 10 lists none of the chest's iron" "$(me_count minecraft:iron_ingot)" 0
e3_press $E3_PRE_ST 256 -12 116 1
check "a third press sets x:storageMode 3 (EQUAL)" "$(e3_data $E3_PRE_ST)" 'x:storageMode": "3"'
same "EQUAL lists the chest's 10 iron" "$(me_count minecraft:iron_ingot)" 10
shot eae3-precise-storage-equal
e3_park $E3_PRE_ST

section "extendedae: slice 3a tag and mod export buses"
e3_reset
e3_cell $E3_TAG_EX tag_export_bus
me_online "the tag export bus is on the network" 35 100 25 4
e3_open $E3_TAG_EX
same "the tag export bus menu has 4 card slots" "$(e3_cards)" "72 73 74 75"
read -r EOX EOY _ <<< "$(e3_origin 209)"
same "the tag export screen is 209 high" "$EOY" 45
shot eae3-tag-export
c close >/dev/null; w 3
e3_text $E3_TAG_EX 209 88 39 "c:ingots"
check "the tag export whitelist wrote x:oreExp c:ingots" "$(e3_data $E3_TAG_EX)" 'x:oreExp": "c:ingots"'
e3_cards_put ae2:speed_card 4 $E3_TAG_EX
for it in minecraft:iron_ingot minecraft:gold_ingot minecraft:cobblestone minecraft:oak_log ae2:certus_quartz_crystal ae2:fluix_crystal; do me_insert $it 64 || no "64 $it went into storage" "$(me_iface_items)"; done
TAG_OUT=$(e3_wait_chest $E3_TAG_EX 64)
echo "  the tag export bus chest holds $TAG_OUT"
same "the tag export bus moved at least 64 ingots" "$([ "$TAG_OUT" -ge 64 ] && echo yes || echo no)" yes
same "and only iron and gold (no cobblestone, log or ae2 item)" "$(e3_items $E3_TAG_EX)" "minecraft:gold_ingot minecraft:iron_ingot"
same "cobblestone was not exported: the network still holds its 64" "$(me_count minecraft:cobblestone)" 64
e3_park $E3_TAG_EX
e3_cell $E3_MOD_EX mod_export_bus
me_online "the mod export bus is on the network" 38 100 25 4
e3_text $E3_MOD_EX 144 68 33 "ae2"
check "the mod export bus wrote x:modid ae2" "$(e3_data $E3_MOD_EX)" 'x:modid": "ae2"'
e3_cards_put ae2:speed_card 4 $E3_MOD_EX
MOD_OUT=$(e3_wait_chest $E3_MOD_EX 64)
echo "  the mod export bus chest holds $MOD_OUT"
same "the mod export bus moved at least 64 items" "$([ "$MOD_OUT" -ge 64 ] && echo yes || echo no)" yes
same "and only ae2 items" "$(e3_items $E3_MOD_EX | tr ' ' '\n' | grep -vc '^ae2:')" 0
e3_park $E3_MOD_EX

section "extendedae: slice 3a precise export bus: exact and batch amounts"
e3_reset
me_insert minecraft:cobblestone 64 || no "64 cobblestone went into storage" "$(me_iface_items)"
e3_cell $E3_PRE_EX precise_export_bus
me_online "the precise export bus is on the network" 29 100 23 4
e3_open $E3_PRE_EX
same "the precise export bus menu has 5 card slots" "$(e3_cards)" "72 73 74 75 76"
read -r XOX XOY _ <<< "$(e3_origin 251)"
same "the precise export screen is 251 high" "$XOY" 24
shot eae3-precise-export
c close >/dev/null; w 3
e3_ghost $E3_PRE_EX 251 16 37 7 minecraft:cobblestone 7
check "config cell 0 holds cobblestone with amount 7" "$(e3_data $E3_PRE_EX)" 'ghosts: "minecraft:cobblestone|0|0| 7;'
PRE_X=$(e3_wait_chest $E3_PRE_EX 7)
w 60
PRE_X=$(eae_count 28 100 23)
echo "  EXACT: the chest holds $PRE_X cobblestone"
same "EXACT moves whole sevens only (and at least one)" "$([ "$PRE_X" -ge 7 ] && [ $((PRE_X % 7)) -eq 0 ] && echo yes || echo no)" yes
e3_chest $E3_PRE_EX
e3_press $E3_PRE_EX 251 -12 36 1
check "the mode button set x:mode 1 (BATCH)" "$(e3_data $E3_PRE_EX)" 'x:mode": "1"'
e3_cards_put ae2:speed_card 4 $E3_PRE_EX
SEVENS=yes; LAST=0
for _ in 1 2 3 4 5 6 7 8; do
  w 5; N=$(eae_count 28 100 23)
  [ $((N % 7)) -eq 0 ] || SEVENS=no
  echo "  BATCH + 4 speed cards: chest $N (+$((N - LAST)))"; LAST=$N
done
same "BATCH with 4 speed cards still moves multiples of 7 every sample" "$SEVENS" yes
same "BATCH moved cobblestone" "$([ "$LAST" -ge 7 ] && echo yes || echo no)" yes
e3_park $E3_PRE_EX

section "extendedae: slice 3a threshold export bus: oak logs above or below 32"
e3_reset
me_insert minecraft:oak_log 64 || no "64 oak logs went into storage" "$(me_iface_items)"
e3_cell $E3_THR_EX threshold_export_bus
me_online "the threshold export bus is on the network" 32 100 23 4
e3_open $E3_THR_EX
same "the threshold export bus menu has 5 card slots" "$(e3_cards)" "72 73 74 75 76"
shot eae3-threshold-export
c close >/dev/null; w 3
e3_ghost $E3_THR_EX 251 16 37 7 minecraft:oak_log 32
check "config cell 0 holds oak logs with amount 32" "$(e3_data $E3_THR_EX)" 'ghosts: "minecraft:oak_log|0|0| 32;'
THR_CHEST=$(e3_wait_chest $E3_THR_EX 33)
w 100
THR_CHEST=$(eae_count 31 100 23); THR_NET=$(me_count minecraft:oak_log)
echo "  GREATER: the chest holds $THR_CHEST and the network $THR_NET"
same "GREATER exports until the network is below 32 (31 or fewer left)" "$([ "$THR_NET" -le 31 ] && [ "$THR_NET" -ge 24 ] && echo yes || echo no)" yes
same "and the chest holds what left the network" "$((THR_CHEST + THR_NET))" 64
e3_reset
e3_chest $E3_THR_EX
e3_press $E3_THR_EX 251 -12 36 1
check "the mode button set x:cmod 1 (LOWER)" "$(e3_data $E3_THR_EX)" 'x:cmod": "1"'
me_insert minecraft:oak_log 64 || no "64 oak logs went into storage" "$(me_iface_items)"
w 200
same "LOWER exports nothing while the network holds 64 (more than 32)" "$(eae_count 31 100 23)" 0
e3_reset
me_insert minecraft:oak_log 30 || no "30 oak logs went into storage" "$(me_iface_items)"
LOW_OUT=$(e3_wait_chest $E3_THR_EX 1)
echo "  LOWER with 30 in the network: the chest holds $LOW_OUT"
same "LOWER exports once the network holds 30 (at most 32)" "$([ "$LOW_OUT" -ge 1 ] && echo yes || echo no)" yes
e3_park $E3_THR_EX

section "extendedae: slice 3a threshold level emitter: hysteresis and emit mode"
e3_reset
me_insert minecraft:iron_ingot 64 || no "64 iron went into storage" "$(me_iface_items)"
# The emitter sits on the up side, driven through its screen and read by its saved emit_on (a lamp beside a cable bus emitter never lit in this kit, not even for ae2:energy_level_emitter).
eae_bus_cell 35 100 23 "1=extendedae:threshold_level_emitter"
w 20
e3_open $E3_EMIT up
same "the up emitter menu shows 1 card slot (part slot 19; the config cell is not a visible slot)" "$(e3_cards)" "19"
read -r LOX LOY _ <<< "$(e3_origin 184)"
same "the emitter screen is 184 high" "$LOY" 58
shot eae3-emitter
c close >/dev/null; w 3
e3_ghost $E3_EMIT 184 145 55 7 minecraft:iron_ingot 1 up
check "the emitter's config cell holds iron" "$(e3_data $E3_EMIT)" 'p1: {nbt: {[^}]*ghosts: "minecraft:iron_ingot|0|0|'
e3_text $E3_EMIT 184 61 40 "40"
e3_text $E3_EMIT 184 61 75 "20"
EMIT=$(e3_data $E3_EMIT)
check "the upper box wrote x:upperValue 40" "$EMIT" 'x:upperValue": "40"'
check "the lower box wrote x:lowerValue 20" "$EMIT" 'x:lowerValue": "20"'
# G: the interface holds G iron out of the network, so the network keeps 64 - G.
e3_hold(){
  cmd "data merge block $ME_IFACE {ghosts:\"minecraft:iron_ingot|0|0| $1;;;;;;;;\"}"
  eventually "the interface holds $1 iron, leaving $((64 - $1)) in the network" 10 20 "^$1$" eae_count $ME_IFACE
  w 40
}
e3_emit(){ e3_data $E3_EMIT | grep -o 'p1: {nbt: {[^}]*' | grep -o 'emit_on: [01]L'; }
w 40
check "64 iron: the emitter reads on (emit_on 1)" "$(e3_emit)" "emit_on: 1L"
e3_hold 34
check "30 iron: still on (hysteresis)" "$(e3_emit)" "emit_on: 1L"
e3_hold 45
check "19 iron: off" "$(e3_emit)" "emit_on: 0L"
e3_hold 34
check "30 iron again: still off" "$(e3_emit)" "emit_on: 0L"
e3_hold 24
check "40 iron: on" "$(e3_emit)" "emit_on: 1L"
e3_press $E3_EMIT 184 -12 16 1 "" up
check "the emit mode button sets below" "$(e3_data $E3_EMIT)" 'p1: {nbt: {[^}]*below: 1'
w 40
check "emit mode flipped, 40 iron: off (inverted)" "$(e3_emit)" "emit_on: 0L"
e3_hold 0
check "flipped, 64 iron: off" "$(e3_emit)" "emit_on: 0L"
e3_hold 45
check "flipped, 19 iron: on" "$(e3_emit)" "emit_on: 1L"
e3_hold 34
check "flipped, 30 iron: still on (hysteresis inverted)" "$(e3_emit)" "emit_on: 1L"
e3_hold 24
check "flipped, 40 iron: off" "$(e3_emit)" "emit_on: 0L"
e3_hold 34
check "flipped, back to 30 iron: still off" "$(e3_emit)" "emit_on: 0L"
e3_hold 45
e3_hold 34
check "flipped, 19 then 30 iron: on again" "$(e3_emit)" "emit_on: 1L"

section "extendedae: slice 3a active formation plane: place, drop and inverter"
cmd 'data merge block '"$ME_IFACE"' {ghosts:";;;;;;;;"}'; w 40
e3_reset
for it in minecraft:cobblestone minecraft:oak_log minecraft:iron_ingot; do me_insert $it 64 || no "64 $it went into storage" "$(me_iface_items)"; done
e3_cell $E3_PLANE active_formation_plane
cmd "setblock 37 100 23 minecraft:air"
me_online "the active formation plane is on the network" 38 100 23 4
e3_open $E3_PLANE
same "the plane menu has 5 card slots" "$(e3_cards)" "72 73 74 75 76"
read -r FOX FOY _ <<< "$(e3_origin 251)"
same "the plane screen is 251 high" "$FOY" 24
shot eae3-plane
c close >/dev/null; w 3
e3_ghost $E3_PLANE 251 16 37 7 minecraft:cobblestone 1
check "the plane's config cell 0 holds cobblestone" "$(e3_data $E3_PLANE)" 'ghosts: "minecraft:cobblestone|0|0|'
eventually "place mode puts a cobblestone block in front of the plane" 20 10 "cobblestone" e3_front $E3_PLANE
same "and takes one cobblestone from the network" "$(me_count minecraft:cobblestone)" 63
cmd "setblock 37 100 23 minecraft:air"
e3_cards_put ae2:speed_card 1 $E3_PLANE
e3_press $E3_PLANE 251 -12 56 1
check "the place button sets drop mode (drop_items)" "$(e3_data $E3_PLANE)" 'drop_items: 1'
w 5
c tp 30 101 36 >/dev/null; w 60
DROP_NET=$(me_count minecraft:cobblestone)
echo "  drop mode: the network holds $DROP_NET cobblestone"
DROPPED=$((63 - DROP_NET))
same "drop mode moves cobblestone from the network in multiples of 8" "$([ "$DROPPED" -ge 8 ] && [ $((DROPPED % 8)) -eq 0 ] && echo yes || echo no)" yes
ITEMS=$(c entities | python3 -c '
import json, sys
d = json.load(sys.stdin)
es = d.get("entities", d if isinstance(d, list) else [])
print(sum(e["item"]["count"] for e in es if e.get("kind") == "item" and e["item"]["item"] == "minecraft:cobblestone"))' 2>/dev/null)
echo "  cobblestone items on the ground: $ITEMS"
same "the dropped cobblestone lies in front of the plane (in eights, at least what the count saw leave)" "$([ "$ITEMS" -ge "$DROPPED" ] && [ $((ITEMS % 8)) -eq 0 ] && echo yes || echo no)" yes
cmd "kill @e[type=item]"
e3_cards_put ae2:inverter_card 1 $E3_PLANE
e3_press $E3_PLANE 251 -12 56 1
nocheck "the place button is back to place mode" "$(e3_data $E3_PLANE)" 'drop_items: 1'
cmd "setblock 37 100 23 minecraft:air"
eventually "the inverter plane places a block that is not cobblestone (an oak log)" 30 10 "oak_log" e3_front $E3_PLANE
nocheck "and that block is not cobblestone" "$(e3_front $E3_PLANE)" "cobblestone"

section "extendedae: slice 3a state persists across kit_relaunch"
e3_hold 45
same "before the restart the flipped emitter is on at 19 iron" "$(e3_emit)" "emit_on: 1L"
e3_chest $E3_TAG_ST; e3_chest $E3_MOD_ST
w 10
kit_relaunch
c tp 28 101 28 >/dev/null; w 100
for u in "tag_storage_bus 26 25" "mod_storage_bus 29 25" "precise_storage_bus 32 25" "tag_export_bus 35 25" "mod_export_bus 38 25" "precise_export_bus 29 23" "threshold_export_bus 32 23" "active_formation_plane 38 23"; do
  set -- $u
  check "after the restart the cell keeps its $1 id" "$(e3_data $2 $3)" "id: \"extendedae:$1\""
  me_online "after the restart the $1 is back on the network" $2 100 $3 4
done
check "after the restart the emitter keeps its id" "$(e3_data $E3_EMIT)" 'id: "extendedae:threshold_level_emitter"'
check "after the restart the tag storage bus keeps its whitelist" "$(e3_data $E3_TAG_ST)" 'x:oreExp": "c:ingots/\*"'
check "after the restart the mod storage bus keeps its modid" "$(e3_data $E3_MOD_ST)" 'x:modid": "ae2"'
PRE_ST=$(e3_data $E3_PRE_ST)
check "after the restart the precise storage bus keeps its mode" "$PRE_ST" 'x:storageMode": "3"'
check "after the restart the precise storage bus keeps its ghost amount" "$PRE_ST" 'ghosts: "minecraft:iron_ingot|0|0| 10;'
check "after the restart the tag export bus keeps its whitelist" "$(e3_data $E3_TAG_EX)" 'x:oreExp": "c:ingots"'
check "after the restart the mod export bus keeps its modid" "$(e3_data $E3_MOD_EX)" 'x:modid": "ae2"'
PRE_XD=$(e3_data $E3_PRE_EX)
check "after the restart the precise export bus keeps mode BATCH" "$PRE_XD" 'x:mode": "1"'
check "after the restart the precise export bus keeps its ghost amount" "$PRE_XD" 'ghosts: "minecraft:cobblestone|0|0| 7;'
THR_XD=$(e3_data $E3_THR_EX)
check "after the restart the threshold export bus keeps mode LOWER" "$THR_XD" 'x:cmod": "1"'
check "after the restart the threshold export bus keeps its ghost amount" "$THR_XD" 'ghosts: "minecraft:oak_log|0|0| 32;'
EMIT=$(e3_data $E3_EMIT)
check "after the restart the emitter keeps its upper value" "$EMIT" 'x:upperValue": "40"'
check "after the restart the emitter keeps its lower value" "$EMIT" 'x:lowerValue": "20"'
check "after the restart the emitter keeps its emit mode" "$EMIT" 'p1: {nbt: {[^}]*below: 1'
same "after the restart the emitter is on at 19 iron again" "$(e3_emit)" "emit_on: 1L"
cmd 'data merge block '"$ME_IFACE"' {ghosts:";;;;;;;;"}'; w 60
check "after the restart the plane keeps its config cell" "$(e3_data $E3_PLANE)" 'ghosts: "minecraft:cobblestone|0|0|'
me_insert minecraft:gold_ingot 16 || no "16 gold went into storage" "$(me_iface_items)"
eventually "after the restart the tag storage bus still takes gold (its wildcard whitelist works)" 20 10 "^16$" eae_count 25 100 25
me_insert ae2:certus_quartz_crystal 16 || no "16 certus quartz went into storage" "$(me_iface_items)"
eventually "after the restart the mod storage bus still takes ae2 items" 20 10 "^16$" eae_count 28 100 25

section "extendedae: slice 3a recipes"
skip "slice 3a: the nine recipes (tag/mod storage and export buses, threshold level emitter, active formation plane, precise export and storage buses, threshold export bus) are not driven (sunrise-ctl has no recipe-craft command, as in slice 2)"

section "extendedae: slice 3a emitter redstone output"
skip "slice 3a: a redstone lamp beside a cable bus level emitter never lit in this kit (ae2:level_emitter and ae2:energy_level_emitter parts included), so the emitter's output is read from its saved emit_on"

# N: cell N's look string of the ex drive at EX_DRIVE.
eae_cell_look_at(){ ae2say data get block $EX_DRIVE | python3 -c 'import re, sys; m = re.search(r"cells: \[([^\]]*)\]", sys.stdin.read()); print([s.strip().strip("\"") for s in m.group(1).split(",")][int(sys.argv[1])])' "$1"; }
# X Y Z: how many charged certus quartz crystals the container holds.
eae_charged(){ c container "$@" | python3 -c 'import json, sys; print(sum(s["count"] for s in json.load(sys.stdin).get("slots", []) if s and s["item"] == "ae2:charged_certus_quartz_crystal"))'; }
# X Y Z: how many cell looks the drive's block data lists.
eae_looks(){ ae2say data get block "$@" | python3 -c 'import re, sys; m = re.search(r"cells: \[([^\]]*)\]", sys.stdin.read()); print(len(m.group(1).split(",")))'; }
# KEY: how much of a cell key (`minecraft:stick|0|0|`, `~minecraft:water|0|0|`) the cells of the ex drive at EX_DRIVE hold, after a save.
eae_stored(){
  c save >/dev/null; w 5
  ae2say data get block $EX_DRIVE | python3 -c '
import re, sys
text, key, total = sys.stdin.read(), sys.argv[1], 0
for a, k in re.findall(r"\"ae2:cell\": \{a: \[L; ([^\]]*)\], k: \[([^\]]*)\]\}", text):
    for kk, aa in zip([x.strip().strip("\"") for x in k.split(",")], [int(x.strip().rstrip("L")) for x in a.split(",")]):
        total += aa if kk == key else 0
print(total)' "$1"
}
# The crafting CPU's job ends within N server ticks of a frozen game (prints the ticks stepped, N+1 when it is still running).
eae_job_ticks(){
  local n=0 max=${1:-120}
  while [ "$n" -lt "$max" ]; do
    say "tick step 1" >/dev/null; sleep 0.15; n=$((n + 1))
    ae2say ae2debug eta | grep -q "No crafting CPU" && { echo "$n"; return 0; }
  done
  echo "$((max + 1))"
}
# SHOT OX OY: a hash of the open ex assembler screen's 3x3 grid.
eae_grid_hash(){ eae_crop_hash "$1" 534 "$(($2 + 28))" "$(($3 + 29))" "$(($2 + 84))" "$(($3 + 85))"; }
# X Y Z: the block id at the position.
eae_block(){ c block "$@" | python3 -c 'import json, sys; print(json.load(sys.stdin)["block"])'; }

section "extendedae: slice 3b fixture: a second network south of the first, with the extended machines around its spine"
pad 20 20 40 40 100
c tp 28 101 30 >/dev/null; w 20
me_network 24 100 22
EX_DRIVE="26 100 24"
cmd "item replace block $ME_DRIVE container.0 with minecraft:air"
for z in 25 26 27 28 29 30 31 32 33; do cmd "setblock 25 100 $z ae2:fluix_glass_cable"; done
cmd "setblock 24 100 24 ae2:1k_crafting_storage"
w 20
me_online "the second network's controller is online" $ME_CONTROLLER

section "extendedae: slice 3b ex_drive: 20 cell slots, own menu, back face, priority tab, hopper"
cmd "setblock $EX_DRIVE extendedae:ex_drive[facing=south]"
w 30
me_online "the ex drive joins the network (its back is to the cable side)" $EX_DRIVE
check "the ex drive is the extended block" "$(c block $EX_DRIVE)" 'extendedae:ex_drive'
DRIVE_DATA=$(ae2say data get block $EX_DRIVE)
same "the block data lists 20 cell looks" "$(eae_looks $EX_DRIVE)" 20
FULL1K='ae2:item_storage_cell_1k[custom_data={"ae2:cell":{a:[L;8128L],k:["minecraft:cobblestone|0|0|"]}}]'
cmd "item replace block $EX_DRIVE container.0 with $FULL1K"
cmd "item replace block $EX_DRIVE container.19 with ae2:item_storage_cell_1k"
w 20
me_insert minecraft:dirt 64 || no "64 dirt went into storage" "$(me_iface_items)"
me_insert minecraft:cobblestone 64 || no "64 cobblestone went into storage" "$(me_iface_items)"
c save >/dev/null; w 10
same "cell 0 (full of cobblestone) shows its full look" "$(eae_cell_look_at 0)" "1k_item_cell:4"
same "cell 19, the last of 20, took the overflow (its look is not empty)" "$(eae_cell_look_at 19)" "1k_item_cell:2"
same "the two types are stored: dirt 64" "$(eae_stored 'minecraft:dirt|0|0|')" 64
eae_stand 26.5 100 27.5; c look-at block $EX_DRIVE >/dev/null; w 3
c interact $EX_DRIVE >/dev/null; w 15
check "the ex drive opens its own screen" "$(eae_title)" "ME Extended Drive"
same "the ex drive menu has 20 cell slots" "$(eae_menu_slots)" 20
read -r X0 Y0 _ <<< "$(eae_widget 0)"; read -r X9 Y9 _ <<< "$(eae_widget 9)"; read -r X10 Y10 _ <<< "$(eae_widget 10)"; read -r X19 Y19 _ <<< "$(eae_widget 19)"
same "cells 0 and 9 are the left group's top-left and bottom-right" "$((X9 - X0)) $((Y9 - Y0))" "18 72"
same "cell 10 starts the right group 75 pixels to the right of cell 0" "$((X10 - X0)) $((Y10 - Y0))" "75 0"
same "cell 19 is the right group's bottom-right" "$((X19 - X0)) $((Y19 - Y0))" "93 72"
same "the menu holds the full cell in slot 0" "$(eae_menu_item 0)" "ae2:item_storage_cell_1k"
same "the menu holds the other cell in slot 19" "$(eae_menu_item 19)" "ae2:item_storage_cell_1k"
shot ex-drive
c click-at "$((X0 + 154 - 34 + 11))" "$((Y0 - 16 + 11))" >/dev/null; w 8
same "the priority tab opens the priority screen" "$(eae_title)" "Priority"
c close >/dev/null; w 5
eae_stand 26.5 100 23.5; c look-at 26.5 100.5 24.0 >/dev/null; w 5
shot ex-drive-back-with
cmd "item replace block $EX_DRIVE container.19 with minecraft:air"; w 25
shot ex-drive-back-without
BACK_WITH=$(eae_crop_hash "$EVIDENCE_STEM-ex-drive-back-with.png" 534 240 150 340 182)
BACK_WITHOUT=$(eae_crop_hash "$EVIDENCE_STEM-ex-drive-back-without.png" 534 240 150 340 182)
echo "  back face hashes: with $BACK_WITH, without $BACK_WITHOUT"
if [ "$BACK_WITH" != "$BACK_WITHOUT" ]; then ok "the back face draws slot 19's cell (its pixels change when the cell leaves)"; else no "the back face draws slot 19's cell" "$BACK_WITH"; fi
cmd "setblock 26 101 24 minecraft:hopper[facing=down]"
cmd "item replace block 26 101 24 container.0 with ae2:item_storage_cell_1k"
w 30
check "a hopper above inserts a cell into the first free slot (1)" "$(ae2say data get block $EX_DRIVE)" 'Slot: 1b, id: "ae2:item_storage_cell_1k"'
cmd "setblock 26 101 24 minecraft:air"

section "extendedae: slice 3b drive_upgrade turns an AE2 drive into an ex drive in place (survival, sneak-use)"
cmd "setblock 32 100 28 ae2:drive[facing=north]"
cmd "item replace block 32 100 28 container.0 with ae2:item_storage_cell_1k"
cmd "item replace block 32 100 28 container.9 with ae2:item_storage_cell_4k"
cmd "setblock 34 100 28 ae2:drive[facing=north]"
w 10
cmd "gamemode survival"
HOLD extendedae:drive_upgrade 3
eae_sneak_block x 32 100 28
UPG=$(ae2say data get block 32 100 28)
check "drive_upgrade turns the AE2 drive into the ex drive" "$UPG" 'id: "ae2:ex_drive"'
check "the cell in slot 0 is kept" "$UPG" 'Slot: 0b, id: "ae2:item_storage_cell_1k"'
check "the cell in slot 9 is kept" "$UPG" 'Slot: 9b, id: "ae2:item_storage_cell_4k"'
same "the drive now lists 20 cell looks" "$(eae_looks 32 100 28)" 20
same "one upgrade is used up in survival" "$(eae_have extendedae:drive_upgrade)" 2
eae_stand 34.5 100 30.5; c look-at block 34 100 28 >/dev/null; w 3; c interact 34 100 28 >/dev/null; w 12
check "an unsneaked use opens the AE2 drive" "$(eae_title)" "ME Drive"
c close >/dev/null; w 3
check "and leaves the drive as it was" "$(c block 34 100 28)" '"block":"ae2:drive"'
same "and keeps the item" "$(eae_have extendedae:drive_upgrade)" 2
cmd "item replace entity @s hotbar.0 with minecraft:air"; cmd "gamemode creative"; w 3

section "extendedae: slice 3b ex_io_port: 17 slots, five speed cards, 2,000,000 items in a few ticks"
for s in 2 3 4 5; do cmd "item replace block $EX_DRIVE container.$s with ae2:item_storage_cell_256k"; done
cmd "setblock 24 100 25 extendedae:ex_io_port"
w 30
me_online "the ex IO port joins the network" 24 100 25
BIG='ae2:item_storage_cell_256k[custom_data={"ae2:cell":{a:[L;2000000L],k:["minecraft:cobblestone|0|0|"]}}]'
cmd "item replace block 24 100 25 container.0 with $BIG"
w 40
BIG_LEFT=$(ae2say data get block 24 100 25 | grep -o 'a: \[L; [0-9]*L\]' | grep -o '[0-9]*')
echo "  control, no cards: $BIG_LEFT of 2000000 left in the input cell after 40 ticks"
same "control: with no cards the input cell is still in its slot and mostly full" "$([ -n "$BIG_LEFT" ] && [ "$BIG_LEFT" -gt 1500000 ] && echo yes || echo no)" yes
cmd "item replace entity @s hotbar.7 with ae2:speed_card 8"; cmd "item replace entity @s hotbar.6 with ae2:redstone_card 2"
eae_stand 24.5 100 27.5; c look-at block 24 100 25 >/dev/null; w 3
c interact 24 100 25 >/dev/null; w 15
check "the ex IO port opens its own screen" "$(eae_title)" "ME Extended IO Port"
same "the menu has 12 cell slots and 5 card slots" "$(eae_menu_slots)" 17
for n in 12 13 14 15 16; do
  read -r CX CY _ <<< "$(eae_widget $n)"
  c click-slot 7 >/dev/null; w 2; c click-at "$((CX + 8))" "$((CY + 8))" >/dev/null; w 2; c click-slot 7 >/dev/null; w 2
done
same "all five card slots took a speed card" "$(for n in 12 13 14 15 16; do eae_menu_item $n; done | sort | uniq -c | tr -s ' ')" " 5 ae2:speed_card"
shot ex-io-port
c close >/dev/null; w 3
t0=$(gametime)
eventually "with five cards the 2,000,000 cobblestone cell leaves the input slot (it moved the lot)" 10 4 "^empty$" eae_slot 24 100 25 0
echo "  five cards: input cell empty $(( $(gametime) - t0 )) ticks after the cards went in"
check "the emptied cell is in an output slot" "$(eae_slot 24 100 25 6)" 'ae2:item_storage_cell_256k x1'
nocheck "and holds nothing" "$(ae2say data get block 24 100 25)" '"ae2:cell":'
STORED=$(eae_stored 'minecraft:cobblestone|0|0|')
echo "  cobblestone now stored: $STORED"
same "the network took the 2,000,000 cobblestone" "$([ "$STORED" -ge 2000000 ] && echo yes || echo no)" yes
TICK=$(say "tick query" | python3 -c 'import json, re, sys; t = " ".join(json.load(sys.stdin)["chat"]); print(re.search(r"P99: ([0-9.]+)ms", t).group(1))')
echo "  tick time P99 over the last 100 ticks: ${TICK} ms (F-23)"
same "the tick that moved a million items stays under 50 ms (P99)" "$(python3 -c 'import sys; print("yes" if float(sys.argv[1]) < 50 else "no")' "$TICK")" yes
cmd "item replace block 24 100 25 container.16 with minecraft:air"; w 3
c interact 24 100 25 >/dev/null; w 15
read -r CX CY _ <<< "$(eae_widget 16)"
c click-slot 6 >/dev/null; w 2; c click-at "$((CX + 8))" "$((CY + 8))" >/dev/null; w 2; c click-slot 6 >/dev/null; w 2
same "the fifth slot takes a redstone card" "$(eae_menu_item 16)" "ae2:redstone_card"
c close >/dev/null; w 3
cmd "item replace entity @s hotbar.7 with minecraft:air"; cmd "item replace entity @s hotbar.6 with minecraft:air"

section "extendedae: slice 3b ex_molecular_assembler: eight jobs at once, own paged screen"
me_insert minecraft:oak_planks 64 || no "64 planks went into storage" "$(me_iface_items)"
cmd "setblock 26 100 26 extendedae:ex_molecular_assembler"
cmd "setblock 26 100 27 ae2:pattern_provider"
cmd 'item replace block 26 100 27 container.0 with ae2:crafting_pattern[custom_data={"ae2:pattern":{in:["1*minecraft:oak_planks|0|0|","1*minecraft:oak_planks|0|0|"],out:["4*minecraft:stick|0|0|"],grid:["0","3"]}}] 1'
w 40
me_online "the ex assembler joins the network" 26 100 26
me_online "the provider beside it joins the network" 26 100 27
eae_stand 27.5 100 26.5; c look-at block 26 100 26 >/dev/null; w 3
c interact 26 100 26 >/dev/null; w 15
check "the ex assembler opens its own screen" "$(eae_title)" "Extended Molecular Assembler"
read -r SX SY _ <<< "$(eae_widget 6)"
AOX=$((SX - 29)); AOY=$((SY - 30))
shot ex-assembler-idle
IDLE=$(eae_grid_hash "$EVIDENCE_STEM-ex-assembler-idle.png" "$AOX" "$AOY")
c close >/dev/null; w 3
plan_begin 25 100 25 minecraft:stick 32 >/dev/null; plan_wait 25 100 25 200 >/dev/null
c interact 26 100 26 >/dev/null; w 15
say "tick freeze" >/dev/null
check "the 32-stick job starts (8 crafts of 4)" "$(ae2say ae2debug plan 25 100 25 start)" "^started "
say "tick step 1" >/dev/null; sleep 0.4
BUSY=0
for p in 0 1 2 3 4 5 6 7; do
  shot asm-page >/dev/null
  [ "$(eae_grid_hash "$EVIDENCE_STEM-asm-page.png" "$AOX" "$AOY")" != "$IDLE" ] && BUSY=$((BUSY + 1))
  [ "$p" -lt 7 ] && { c click-at "$((AOX - 10))" "$((AOY + 16))" >/dev/null; sleep 0.3; }
done
echo "  pages with a job after one tick: $BUSY"
same "after one tick a job page shows its grid" "$([ "$BUSY" -ge 1 ] && echo yes || echo no)" yes
say "tick unfreeze" >/dev/null
c close >/dev/null; w 80
same "the 8 crafts delivered 32 sticks to storage" "$(eae_stored 'minecraft:stick|0|0|')" 32
me_insert minecraft:oak_planks 64 || no "64 planks went into storage" "$(me_iface_items)"
plan_begin 25 100 25 minecraft:stick 32 >/dev/null; plan_wait 25 100 25 200 >/dev/null
say "tick freeze" >/dev/null
ae2say ae2debug plan 25 100 25 start >/dev/null
EX_STEPS=$(eae_job_ticks 120)
say "tick unfreeze" >/dev/null; w 20
cmd "setblock 26 100 26 ae2:molecular_assembler"; w 20
me_insert minecraft:oak_planks 64 || no "64 planks went into storage" "$(me_iface_items)"
plan_begin 25 100 25 minecraft:stick 32 >/dev/null; plan_wait 25 100 25 200 >/dev/null
say "tick freeze" >/dev/null
ae2say ae2debug plan 25 100 25 start >/dev/null
AE_STEPS=$(eae_job_ticks 150)
say "tick unfreeze" >/dev/null; w 20
echo "  32 sticks: ex assembler $EX_STEPS ticks, AE2 assembler $AE_STEPS ticks"
same "the ex assembler finishes the 8 crafts in 12 ticks or fewer" "$([ "$EX_STEPS" -le 12 ] && echo yes || echo no)" yes
same "AE2's single assembler needs at least half as long again" "$([ "$((AE_STEPS * 2))" -ge $((EX_STEPS * 3)) ] && echo yes || echo no)" yes
cmd "setblock 26 100 26 extendedae:ex_molecular_assembler"; w 20
cmd "item replace entity @s hotbar.7 with ae2:speed_card 8"; w 3
c interact 26 100 26 >/dev/null; w 15
for n in 1 2 3 4 5; do
  read -r CX CY _ <<< "$(eae_widget $n)"
  c click-slot 7 >/dev/null; w 2; c click-at "$((CX + 8))" "$((CY + 8))" >/dev/null; w 2; c click-slot 7 >/dev/null; w 2
done
same "the five card slots of the ex assembler take speed cards" "$(for n in 1 2 3 4 5; do eae_menu_item $n; done | sort | uniq -c | tr -s ' ')" " 5 ae2:speed_card"
c close >/dev/null; w 3
me_insert minecraft:oak_planks 64 || no "64 planks went into storage" "$(me_iface_items)"
plan_begin 25 100 25 minecraft:stick 32 >/dev/null; plan_wait 25 100 25 200 >/dev/null
say "tick freeze" >/dev/null
ae2say ae2debug plan 25 100 25 start >/dev/null
CARD_STEPS=$(eae_job_ticks 120)
say "tick unfreeze" >/dev/null; w 20
echo "  with five cards: $CARD_STEPS ticks"
same "with five speed cards the 8 crafts finish in no more ticks" "$([ "$CARD_STEPS" -le "$EX_STEPS" ] && echo yes || echo no)" yes
cmd "item replace entity @s hotbar.7 with minecraft:air"

section "extendedae: slice 3b ex_inscriber: four jobs at once, settings, stack size, hopper rules"
cmd "setblock 24 100 32 extendedae:ex_inscriber[facing=west]"
cmd "setblock 24 99 32 minecraft:hopper"
w 30
me_online "the ex inscriber joins the network (not on its front)" 24 100 32
for t in 0 1 2 3; do
  cmd "item replace block 24 100 32 container.$((4 * t)) with ae2:logic_processor_press"
  cmd "item replace block 24 100 32 container.$((4 * t + 2)) with minecraft:gold_ingot 8"
done
w 10
eventually "thread 0 made a printed logic processor" 12 20 "ae2:printed_logic_processor" eae_slot 24 100 32 3
eventually "thread 1 made one at the same time" 6 20 "ae2:printed_logic_processor" eae_slot 24 100 32 7
eventually "thread 2 made one" 6 20 "ae2:printed_logic_processor" eae_slot 24 100 32 11
eventually "thread 3 made one (all four within about 120 ticks)" 6 20 "ae2:printed_logic_processor" eae_slot 24 100 32 15
eventually "the hopper below pulls the output processors" 10 10 'ae2:printed_logic_processor' eae_slot 24 99 32 0
w 60
HOPPER=$(c container 24 99 32 | python3 -c 'import json, sys; print(" ".join(sorted({s["item"] for s in json.load(sys.stdin)["slots"] if s})))')
same "the hopper pulled nothing but outputs (no press, no gold)" "$HOPPER" "ae2:printed_logic_processor"
cmd "data merge block 24 100 32 {separate_sides:1b}"
cmd "item replace block 24 99 32 container.0 with minecraft:air"; cmd "item replace block 24 99 32 container.1 with minecraft:air"
cmd "item replace block 24 99 32 container.2 with minecraft:air"; cmd "item replace block 24 99 32 container.3 with minecraft:air"; cmd "item replace block 24 99 32 container.4 with minecraft:air"
cmd "item replace block 24 100 32 container.1 with ae2:silicon_press"
w 40
same "with separate sides the hopper below pulls the bottom press" "$(eae_slot 24 99 32 0)" "ae2:silicon_press x1"
cmd "data merge block 24 100 32 {separate_sides:0b}"
cmd "setblock 24 99 32 minecraft:stone"
for s in 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do cmd "item replace block 24 100 32 container.$s with minecraft:air"; done
cmd "setblock 24 101 32 minecraft:hopper"
cmd "item replace block 24 101 32 container.0 with minecraft:gold_ingot 16"
w 100
STACKED=$(eae_slot 24 100 32 2 | grep -o 'x[0-9]*' | tr -d x)
same "with the stack size 64 a hopper above stacks the gold in one middle slot (more than 4)" "$([ "${STACKED:-0}" -gt 4 ] && echo yes || echo no)" yes
cmd "data merge block 24 100 32 {stacksize:1}"
for s in 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do cmd "item replace block 24 100 32 container.$s with minecraft:air"; done
cmd "item replace block 24 101 32 container.0 with minecraft:gold_ingot 16"
w 100
same "with the stack size 1 each middle slot takes one" "$(eae_slot 24 100 32 2) / $(eae_slot 24 100 32 6)" "minecraft:gold_ingot x1 / minecraft:gold_ingot x1"
cmd "data merge block 24 100 32 {stacksize:64}"
cmd "setblock 24 101 32 minecraft:air"
eae_stand 22.5 100 33.5; c look-at block 24 100 32 >/dev/null; w 3
c interact 24 100 32 >/dev/null; w 15
check "the ex inscriber opens its own screen" "$(eae_title)" "Extended Inscriber"
shot ex-inscriber
read -r _ MAGENTA <<< "$(eae_pixels "$EVIDENCE_STEM-ex-inscriber.png" "$(eae_gui_width)" 0 0 534 300)"
same "the ex inscriber screen draws no missing-texture pixels" "$MAGENTA" 0
c close >/dev/null; w 3
cmd "data merge block 24 100 32 {auto_export:1b}"
cmd "setblock 23 100 32 minecraft:chest"
cmd "item replace block 24 100 32 container.0 with ae2:logic_processor_press"
cmd "item replace block 24 100 32 container.2 with minecraft:gold_ingot 4"
chest_count(){ eae_count 23 100 32; }
eventually "auto export pushes the printed processor into the chest beside it" 16 20 "^[1-9]" chest_count

section "extendedae: slice 3b ex_charger: four items, 3,200 AE buffer, crank on its sides only"
cmd "setblock 24 100 28 extendedae:ex_charger[facing=west]"
w 20
me_online "the ex charger joins the network" 24 100 28
cmd "gamemode survival"
HOLD ae2:certus_quartz_crystal 4
for _ in 1 2 3 4; do eae_stand 24.5 100 30.5; c look-at block 24 100 28 >/dev/null; w 3; c interact 24 100 28 >/dev/null; w 6; done
same "four uses put four crystals into the charger" "$(eae_count 24 100 28)" 4
same "the hand's stack is used up" "$(eae_have ae2:certus_quartz_crystal)" 0
cmd "gamemode creative"
eventually "after enough ticks all four crystals are charged" 14 40 "^4$" eae_charged 24 100 28
same "an empty-handed use throws the first stored crystal out of the front" "$(HOLD minecraft:air 1; eae_stand 24.5 100 30.5; c look-at block 24 100 28 >/dev/null; w 3; c interact 24 100 28 >/dev/null; w 10; eae_count 24 100 28)" 3
c interact 24 100 28 >/dev/null; w 5; c interact 24 100 28 >/dev/null; w 5; c interact 24 100 28 >/dev/null; w 5; c interact 24 100 28 >/dev/null; w 5
same "uses with an empty hand empty the charger" "$(eae_count 24 100 28)" 0
cmd "setblock 35 100 35 extendedae:ex_charger[facing=south]"
cmd "setblock 35 100 34 ae2:crank[facing=north]"
cmd "setblock 35 100 36 ae2:crank[facing=south]"
w 25
same "a crank sits on the charger's side" "$(eae_block 35 100 34)" "ae2:crank"
same "a crank on its front does not stay (nothing takes it)" "$(eae_block 35 100 36)" "minecraft:air"
eae_stand 36.5 100 33.5; c look-at block 35 100 34 >/dev/null; w 3
for _ in 1 2 3; do c interact 35 100 34 >/dev/null; w 22; done
CRANKED=$(ae2say data get block 35 100 35 | grep -o 'internalCurrentPower: [0-9.]*' | grep -o '[0-9.]*$')
echo "  the off-grid charger holds $CRANKED AE after three turns"
same "three crank turns put 480 AE into the charger (160 each)" "$CRANKED" "480.0"
cmd "setblock 35 100 35 minecraft:air"; cmd "setblock 35 100 34 minecraft:air"

section "extendedae: slice 3b crystal_fixer: charged crystals only, three stages, never flawless"
cmd "setblock 24 100 30 extendedae:crystal_fixer[facing=west]"
cmd "setblock 23 100 30 ae2:quartz_block"
cmd "setblock 24 100 33 extendedae:crystal_fixer[facing=west]"
cmd "setblock 23 100 33 ae2:flawless_budding_quartz"
w 20
me_online "the crystal fixer joins the network by its back" 24 100 30
cmd "gamemode survival"
HOLD ae2:certus_quartz_crystal 5
eae_stand 24.5 100 32.5; c look-at block 24 100 30 >/dev/null; w 3; c interact 24 100 30 >/dev/null; w 6
same "a plain certus quartz crystal is refused (the stack stays in the hand)" "$(eae_have ae2:certus_quartz_crystal)" 5
nocheck "and the fixer holds no fuel" "$(ae2say data get block 24 100 30)" 'Items:'
HOLD ae2:charged_certus_quartz_crystal 5
c look-at block 24 100 30 >/dev/null; w 3; c interact 24 100 30 >/dev/null; w 6
same "charged crystals go in by use (the hand is emptied)" "$(eae_have ae2:charged_certus_quartz_crystal)" 0
check "the fuel slot holds the five (one may already have burnt)" "$(ae2say data get block 24 100 30)" 'count: [45], Slot: 0b, id: "ae2:charged_certus_quartz_crystal"'
cmd "gamemode creative"
cmd "item replace block 24 100 30 container.0 with ae2:charged_certus_quartz_crystal 64"
cmd "item replace block 24 100 33 container.0 with ae2:charged_certus_quartz_crystal 64"
SEEN=""
for _ in $(seq 1 60); do
  b=$(eae_block 23 100 30)
  case " $SEEN " in *" $b "*) ;; *) SEEN="$SEEN $b";; esac
  [ "$b" = "ae2:flawed_budding_quartz" ] && break
  w 20
done
echo "  stages seen:$SEEN"
same "the block in front steps quartz block, damaged, chipped, flawed in order" "$SEEN" " ae2:quartz_block ae2:damaged_budding_quartz ae2:chipped_budding_quartz ae2:flawed_budding_quartz"
w 120
same "it stops at flawed budding quartz" "$(eae_block 23 100 30)" "ae2:flawed_budding_quartz"
same "a flawless block in front of the second fixer is untouched" "$(eae_block 23 100 33)" "ae2:flawless_budding_quartz"
check "the fixer rests at progress 0" "$(ae2say data get block 24 100 30)" 'progress: 0'
cmd "gamemode survival"
HOLD minecraft:air 1
eae_stand 24.5 100 32.5; c look-at block 24 100 30 >/dev/null; w 3; c interact 24 100 30 >/dev/null; w 6
nocheck "an empty-handed use takes the fuel back" "$(ae2say data get block 24 100 30)" 'Slot: 0b'
same "and it comes into the inventory" "$([ "$(eae_have ae2:charged_certus_quartz_crystal)" -gt 0 ] && echo yes || echo no)" yes
cmd "gamemode creative"; cmd "item replace entity @s hotbar.0 with minecraft:air"

section "extendedae: slice 3b caner: FILL and EMPTY of a bucket through a pattern push"
cmd "item replace block $EX_DRIVE container.7 with ae2:fluid_storage_cell_1k[custom_data={\"ae2:cell\":{a:[L;50000L],k:[\"~minecraft:water|0|0|\"]}}]"
cmd "setblock 26 100 29 ae2:pattern_provider"
cmd "setblock 26 101 29 extendedae:caner"
cmd 'item replace block 26 100 29 container.0 with ae2:processing_pattern[custom_data={"ae2:pattern":{in:["1000*~minecraft:water|0|0|","1*minecraft:bucket|0|0|"],out:["1*minecraft:water_bucket|0|0|"]}}] 1'
w 30
me_online "the caner joins the network by its bottom (above the provider)" 26 101 29
me_insert minecraft:bucket 8 || no "8 buckets went into storage" "$(me_iface_items)"
WATER0=$(eae_stored '~minecraft:water|0|0|')
plan_begin 25 100 25 minecraft:water_bucket 2 >/dev/null; plan_wait 25 100 25 100 >/dev/null
check "the FILL job starts" "$(ae2say ae2debug plan 25 100 25 start)" "^started "
w 80
same "two water buckets reached storage" "$(eae_stored 'minecraft:water_bucket|0|0|')" 2
same "they took 2000 mB of water from storage" "$((WATER0 - $(eae_stored '~minecraft:water|0|0|')))" 2000
check "the caner remembers where to eject" "$(ae2say data get block 26 101 29)" 'ejectSide: "DOWN"'
cmd "data merge block 26 101 29 {mode:1b}"
cmd 'item replace block 26 100 29 container.0 with ae2:processing_pattern[custom_data={"ae2:pattern":{in:["1*minecraft:water_bucket|0|0|"],out:["1000*~minecraft:water|0|0|","1*minecraft:bucket|0|0|"]}}] 1'
w 30
plan_begin 25 100 25 minecraft:bucket 2 >/dev/null; plan_wait 25 100 25 100 >/dev/null
check "the EMPTY job starts" "$(ae2say ae2debug plan 25 100 25 start)" "^started "
w 80
same "the water buckets are gone from storage again" "$(eae_stored 'minecraft:water_bucket|0|0|')" 0
same "and the 2000 mB of water are back" "$(eae_stored '~minecraft:water|0|0|')" "$WATER0"
eae_stand 27.5 101 31.5; c look-at block 26 101 29 >/dev/null; w 3; c interact 26 101 29 >/dev/null; w 15
check "the caner opens its own screen" "$(eae_title)" "ME Caner"
shot caner
read -r _ MAGENTA <<< "$(eae_pixels "$EVIDENCE_STEM-caner.png" "$(eae_gui_width)" 0 0 534 300)"
same "the caner screen draws no missing-texture pixels" "$MAGENTA" 0
c close >/dev/null; w 3

section "extendedae: slice 3b circuit_cutter: gold block and 100 mB water make 9 printed logic processors"
cmd "setblock 26 100 32 extendedae:circuit_cutter[facing=north]"
cmd "setblock 26 100 33 extendedae:circuit_cutter[facing=north]"
cmd "setblock 27 100 32 minecraft:chest"
cmd "setblock 26 100 31 minecraft:chest"
w 25
me_online "the cutter joins the network by its side" 26 100 32
cmd "item replace block 26 100 32 container.0 with minecraft:gold_block 2"
cmd 'data merge block 26 100 32 {fluids:[{Fluid:"minecraft:water",Amount:200}],auto_export:1b}'
cmd 'data merge block 26 100 33 {fluids:[{Fluid:"minecraft:water",Amount:500}]}'
cutter_out(){ echo $(($(eae_count 26 100 31) + $(eae_count 27 100 32))); }
eventually "the first gold block turns into 9 printed logic processors in a neighbouring chest within 100 ticks" 10 12 "^9$" cutter_out
check "it used 100 mB of the water" "$(ae2say data get block 26 100 32)" 'Amount: 1[0-9][0-9]\b\|Amount: [0-9][0-9]\b'
eventually "the second gold block follows (18 in the chests)" 12 12 "^18$" cutter_out
same "the other cutter beside it is skipped by the auto export" "$(eae_slot 26 100 33 1)" "empty"
same "the second cutter keeps its tank" "$(ae2say data get block 26 100 33 | grep -o 'Amount: [0-9]*')" "Amount: 500"
eae_stand 28.5 100 34.5; c look-at block 26 100 32 >/dev/null; w 3; c interact 26 100 32 >/dev/null; w 15
check "the cutter opens its own screen" "$(eae_title)" "Circuit Slicer"
shot circuit-cutter
read -r _ MAGENTA <<< "$(eae_pixels "$EVIDENCE_STEM-circuit-cutter.png" "$(eae_gui_width)" 0 0 534 300)"
same "the cutter screen draws no missing-texture pixels" "$MAGENTA" 0
c close >/dev/null; w 3

section "extendedae: slice 3b ingredient_buffer: items and fluids in separate generic slots, dropped when broken"
cmd "item replace block $EX_DRIVE container.6 with ae2:fluid_storage_cell_1k[custom_data={\"ae2:cell\":{a:[L;50000L],k:[\"~minecraft:lava|0|0|\"]}}]"
cmd "setblock 24 100 26 ae2:pattern_provider"
cmd "setblock 23 100 26 extendedae:ingredient_buffer"
cmd 'item replace block 24 100 26 container.0 with ae2:processing_pattern[custom_data={"ae2:pattern":{in:["1*minecraft:iron_ingot|0|0|","1000*~minecraft:lava|0|0|"],out:["1*minecraft:gold_ingot|0|0|"]}}] 1'
w 30
me_insert minecraft:iron_ingot 16 || no "16 iron went into storage" "$(me_iface_items)"
plan_begin 25 100 25 minecraft:gold_ingot 2 >/dev/null; plan_wait 25 100 25 100 >/dev/null
check "the buffer job starts" "$(ae2say ae2debug plan 25 100 25 start)" "^started "
eventually "the provider pushes the iron into the buffer's first slot" 10 10 'buffer: \[{count: 2, id: "minecraft:iron_ingot"}, {amount: 2000, fluid: "minecraft:lava"}' ae2say data get block 23 100 26
check "the buffer lists 36 slots" "$(ae2say data get block 23 100 26)" 'buffer: \[\({[^]]*}, \)\{35\}{[^]]*}\]'
cmd "gamemode survival"
eae_stand 22.5 100 29.5
cmd "setblock 23 100 26 minecraft:air destroy"; w 10
DROPS=$(c entities | python3 -c 'import json, sys; print(" ".join(sorted("%s x%d" % (e["item"]["item"], e["item"]["count"]) for e in json.load(sys.stdin)["entities"] if e["kind"] == "item")))')
echo "  dropped: $DROPS"
check "breaking the buffer drops its iron" "$DROPS" 'minecraft:iron_ingot x2'
check "and the buffer block itself" "$DROPS" 'extendedae:ingredient_buffer x1'
nocheck "the lava is lost (no bucket drops)" "$DROPS" 'lava'
cmd "gamemode creative"

section "extendedae: slice 3b state persists across kit_relaunch"
cmd "setblock 23 100 27 extendedae:ingredient_buffer"
w 5
cmd 'data merge block 23 100 27 {buffer:[{count:5,id:"minecraft:iron_ingot"},{amount:3000,fluid:"minecraft:lava"}]}'; w 5
cmd 'data merge block 26 100 33 {fluids:[{Fluid:"minecraft:water",Amount:500}]}'
cmd "item replace block 24 100 28 container.0 with ae2:charged_certus_quartz_crystal"
cmd "item replace block 24 100 28 container.3 with ae2:certus_quartz_crystal"
cmd "data merge block 24 100 32 {separate_sides:1b,stacksize:1}"
cmd "item replace block 24 100 32 container.6 with minecraft:gold_ingot 1"
cmd "item replace block 24 100 30 container.0 with ae2:charged_certus_quartz_crystal 7"
w 10
kit_relaunch
c tp 28 101 30 >/dev/null; w 100
me_online "after the restart the ex drive is back on the network" $EX_DRIVE
check "after the restart the ex drive is still the 20-slot block" "$(ae2say data get block $EX_DRIVE)" 'id: "ae2:ex_drive"'
check "after the restart the ex drive keeps its full cell in slot 0" "$(ae2say data get block $EX_DRIVE)" 'Slot: 0b, id: "ae2:item_storage_cell_1k"'
same "after the restart cell 0 still draws full" "$(ae2say data get block $EX_DRIVE | python3 -c 'import re, sys; m = re.search(r"cells: \[([^\]]*)\]", sys.stdin.read()); print([s.strip().strip("\"") for s in m.group(1).split(",")][0])')" "1k_item_cell:4"
check "after the restart the upgraded drive is still an ex drive" "$(ae2say data get block 32 100 28)" 'id: "ae2:ex_drive"'
me_online "after the restart the ex IO port is back on the network" 24 100 25
IOP=$(ae2say data get block 24 100 25)
check "after the restart the ex IO port keeps its speed cards" "$IOP" 'Slot: 15b, id: "ae2:speed_card"'
check "and its output cell" "$IOP" 'Slot: 6b, id: "ae2:item_storage_cell_256k"'
me_online "after the restart the ex assembler is back on the network" 26 100 26
eae_stand 27.5 100 26.5; c look-at block 26 100 26 >/dev/null; w 3; c interact 26 100 26 >/dev/null; w 15
same "after the restart the ex assembler keeps its five speed cards" "$(for n in 1 2 3 4 5; do eae_menu_item $n; done | sort | uniq -c | tr -s ' ')" " 5 ae2:speed_card"
c close >/dev/null; w 3
INSC=$(ae2say data get block 24 100 32)
check "after the restart the inscriber keeps separate sides" "$INSC" 'separate_sides: 1b'
check "and the stack size 1" "$INSC" 'stacksize: 1'
check "and its auto export" "$INSC" 'auto_export: 1b'
check "and the gold in its second thread's middle slot" "$INSC" 'Slot: 6b, id: "minecraft:gold_ingot"'
CHG=$(ae2say data get block 24 100 28)
check "after the restart the charger keeps its charged crystal" "$CHG" 'Slot: 0b, id: "ae2:charged_certus_quartz_crystal"'
check "and its buffer" "$CHG" 'internalCurrentPower: [0-9.]*d'
check "and the raw crystal waiting" "$CHG" 'Slot: 3b'
check "after the restart the fixer keeps its fuel" "$(ae2say data get block 24 100 30)" 'count: 7, Slot: 0b, id: "ae2:charged_certus_quartz_crystal"'
check "after the restart the caner keeps its EMPTY mode" "$(ae2say data get block 26 101 29)" 'mode: 1b'
check "and its eject side" "$(ae2say data get block 26 101 29)" 'ejectSide: "DOWN"'
check "after the restart the cutter keeps its tank" "$(ae2say data get block 26 100 33)" 'Amount: 500'
check "and the first cutter its auto export" "$(ae2say data get block 26 100 32)" 'auto_export: 1b'
check "after the restart the buffer keeps its iron and lava in separate slots" "$(ae2say data get block 23 100 27)" 'buffer: \[{count: 5, id: "minecraft:iron_ingot"}, {amount: 3000, fluid: "minecraft:lava"}'
me_online "after the restart the caner is back on the network" 26 101 29
me_online "and the cutter" 26 100 32

section "extendedae: slice 3b recipes"
skip "slice 3b: the ex_drive, ex_drive_upgrade, ex_molecular_assembler, ex_inscriber, ex_charger, ex_io_port, crystal_fixer, caner, circuit_cutter, ingredient_buffer and cutter recipes are not driven (sunrise-ctl has no recipe-craft command)"


section "extendedae: slice 3c recipes (real crafting table)"
cmd "gamemode creative"
pad 34 16 62 46 100
c tp 40 104 24 >/dev/null; w 20
cmd "setblock 35 100 17 minecraft:crafting_table"
# B I G CELLS: crafts in the table at 35 100 17 (CELLS is 9 letters of B, I, G) and prints the result as "item xN".
eae_craft(){
  local items=("$1" "$2" "$3") cells=$4 keys=BIG i s
  cmd "clear @s"
  for i in 0 1 2; do cmd "item replace entity @s hotbar.$i with ${items[$i]} 64"; done
  w 3; face 35 100 17; c interact 35 100 17 >/dev/null; w 8
  for i in 0 1 2; do
    c click-slot $i >/dev/null
    for s in 0 1 2 3 4 5 6 7 8; do [ "${cells:$s:1}" = "${keys:$i:1}" ] && c click-slot $((100 + s)) right >/dev/null; done
    c click-slot $i >/dev/null
  done
  w 5
  c menu | python3 -c 'import json, sys; print(next(("%s x%d" % (s["stack"]["item"], s["stack"]["count"]) for s in json.load(sys.stdin)["slots"] if s["slot"] == 200 and s["stack"]), "nothing"))'
  c close >/dev/null; w 3
}
same "the frame recipe makes 1 frame" "$(eae_craft minecraft:lapis_lazuli minecraft:iron_ingot ae2:quartz_glass BIBIGIBIB)" "extendedae:assembler_matrix_frame x1"
same "the wall recipe makes 1 wall" "$(eae_craft ae2:fluix_smart_cable minecraft:quartz ae2:logic_processor BIBIGIBIB)" "extendedae:assembler_matrix_wall x1"
same "the glass recipe makes 2 glass" "$(eae_craft ae2:fluix_smart_cable ae2:quartz_glass ae2:logic_processor BIBIGIBIB)" "extendedae:assembler_matrix_glass x2"
same "the speed core recipe makes 2" "$(eae_craft ae2:red_lumen_paint_ball ae2:speed_card extendedae:assembler_matrix_wall BIBBGBBIB)" "extendedae:assembler_matrix_speed x2"
same "the craft core recipe makes 2" "$(eae_craft ae2:purple_lumen_paint_ball extendedae:ex_molecular_assembler extendedae:assembler_matrix_wall BIBBGBBIB)" "extendedae:assembler_matrix_crafter x2"
same "the pattern core recipe makes 2" "$(eae_craft ae2:blue_lumen_paint_ball extendedae:ex_pattern_provider extendedae:assembler_matrix_wall BIBBGBBIB)" "extendedae:assembler_matrix_pattern x2"
cmd "clear @s"

section "extendedae: slice 3c survival drops and cable arms"
cmd "gamemode survival"
for kind in frame wall glass pattern crafter speed; do
  cmd "clear @s"; cmd "kill @e[type=minecraft:item]"
  cmd "setblock 36 100 17 extendedae:assembler_matrix_$kind"; w 3
  face 36 100 17
  DROPS=$(c break 36 100 17 --timeout 30 | python3 -c 'import json, sys; print(" ".join("%s x%d" % kv for kv in sorted(json.load(sys.stdin).get("drops", {}).items())))')
  same "a survival player breaking the matrix $kind gets it back" "$DROPS" "extendedae:assembler_matrix_$kind x1"
done
cmd "gamemode creative"; cmd "clear @s"; cmd "kill @e[type=minecraft:item]"
cmd "setblock 36 102 43 ae2:fluix_glass_cable"
cmd "setblock 36 101 43 extendedae:assembler_matrix_frame"
cmd "setblock 36 103 43 extendedae:assembler_matrix_wall"
cmd "setblock 36 102 42 extendedae:assembler_matrix_glass"
cmd "setblock 36 102 44 extendedae:assembler_matrix_pattern"
cmd "setblock 35 102 43 extendedae:assembler_matrix_crafter"
cmd "setblock 37 102 43 extendedae:assembler_matrix_speed"
w 20
check "a cable draws an arm to each of the six matrix blocks" "$(c block 36 102 43)" "down=true,east=true,north=true,south=true,up=true,west=true"
cmd "setblock 36 103 43 minecraft:stone"; w 5
check "control: it draws no arm to stone" "$(c block 36 102 43)" "up=false"
c fill 35 101 42 37 103 44 minecraft:air >/dev/null; w 5

# X Y Z DX DY DZ GLASS CORE...: a matrix box (frame edges, wall faces, GLASS face of glass, cores inside, the last repeating).
eae_matrix(){
  local line
  while read -r line; do cmd "$line"; done < <(python3 - "$@" <<'PY'
import sys
x0, y0, z0, dx, dy, dz = map(int, sys.argv[1:7])
glass, cores = sys.argv[7], sys.argv[8:]
faces = {"west": (0, 0), "east": (0, dx - 1), "down": (1, 0), "up": (1, dy - 1), "north": (2, 0), "south": (2, dz - 1)}
groups = [[], [], [], []]
inner = 0
for y in range(dy):
    for z in range(dz):
        for x in range(dx):
            p = (x, y, z)
            n = sum(p[a] in (0, (dx, dy, dz)[a] - 1) for a in range(3))
            if n >= 2:
                group, kind = (0 if n == 2 else 1), "frame"
            elif n == 1:
                group, kind = 2, "glass" if glass in faces and p[faces[glass][0]] == faces[glass][1] else "wall"
            else:
                group, kind = 3, cores[min(inner, len(cores) - 1)]
                inner += 1
            groups[group].append("setblock %d %d %d extendedae:assembler_matrix_%s" % (x0 + x, y0 + y, z0 + z, kind))
print("\n".join(line for g in groups for line in g))
PY
)
}
# X Y Z DX DY DZ: "total formed powered badshape" over the matrix blocks of a box; badshape counts frames not shaped as their edge.
eae_box(){
  python3 - "$CTL" "$SOCK" "$@" <<'PY'
import json, subprocess, sys
ctl, sock = sys.argv[1:3]
x0, y0, z0, dx, dy, dz = map(int, sys.argv[3:9])
total = formed = powered = bad = 0
for x in range(dx):
    for y in range(dy):
        for z in range(dz):
            reply = subprocess.run([ctl, "--socket", sock, "block", str(x0 + x), str(y0 + y), str(z0 + z)], capture_output=True, text=True).stdout
            state = json.loads(reply)["state"]
            if "assembler_matrix_" not in state:
                continue
            total += 1
            formed += "formed=true" in state
            powered += "powered=true" in state
            if "assembler_matrix_frame" in state:
                inside = [a for a, (v, n) in enumerate(zip((x, y, z), (dx, dy, dz))) if v not in (0, n - 1)]
                want = "column_" + "xyz"[inside[0]] if len(inside) == 1 else "block"
                bad += ("shape=" + want) not in state
print(total, formed, powered, bad)
PY
}
# ITEM INPUTS OUTPUTS: an encoded pattern item with its component, inputs and outputs as "N*item" words.
eae_pattern(){
  local kind=$1 list part e out=""
  for list in "$2" "$3"; do
    part=""
    for e in $list; do part="$part\"${e%%\**}*${e#*\*}|0|0|\","; done
    out="$out$([ -z "$out" ] && echo in || echo out):[${part%,}],"
  done
  echo "${kind}[minecraft:custom_data={\"ae2:pattern\":{${out%,}}}]"
}
# The channels the controller's first cable carries.
eae_channels(){ me_node 41 100 19 | sed 's/.*channels=\([0-9]*\).*/\1/'; }
eae_screen(){ c screen | python3 -c 'import json, sys; print(json.load(sys.stdin)["screen"])'; }
# POS: a core's filled pattern slots as "0 1 ..." from its block data.
eae_core_slots(){ ae2say data get block $* | grep -o 'Slot: [0-9]*b' | sed 's/Slot: \([0-9]*\)b/\1/' | sort -n | paste -sd' '; }
# SHOT GUIW X0 Y0 X1 Y1: the count of red-orange pixels (the crossed-out icon's ring) in a GUI-pixel box.
eae_box_red(){ python3 - "$@" <<'PY'
import sys
from PIL import Image
path, gw, x0, y0, x1, y1 = sys.argv[1], float(sys.argv[2]), *map(float, sys.argv[3:7])
im = Image.open(path).convert("RGB")
k = im.width / gw
print(sum(1 for r, g, b in im.crop((int(x0 * k), int(y0 * k), int(x1 * k), int(y1 * k))).getdata() if r > 200 and g < 110 and b < 60))
PY
}
# X Y Z FROMX FROMZ: stands at FROMX FROMZ on the pad, uses the matrix block, and sets MX MY to the 195x199 screen's origin.
eae_mtx_open(){
  eae_stand "$4" 100 "$5"; c look-at block "$1" "$2" "$3" >/dev/null; w 3
  c interact "$1" "$2" "$3" >/dev/null; w 15
  read -r MX MY <<< "$(c ui | python3 -c 'import json, sys; w = next((w for w in json.load(sys.stdin)["widgets"] if w["id"] == "slot-9"), None); print(int(w["bounds"][0]) - 8, int(w["bounds"][1]) - 117) if w else print(0, 0)')"
}
eae_mtx_a(){ eae_mtx_open 45 101 27 42.5 27.5; }
# LINE COL: the centre of a core slot of the open matrix screen.
eae_mtx_slot(){ echo "$((MX + 16 + 18 * $2)) $((MY + 39 + 18 * $1))"; }
# SHOT LINE COL: "look ink" of that slot in a screenshot.
eae_mtx_look(){ eae_slot_look "$EVIDENCE_STEM-$1.png" "$GUI_W" "$((MX + 8 + 18 * $3))" "$((MY + 31 + 18 * $2))"; }
# Moves the pointer off every tooltip (the title area takes no click).
eae_mtx_park(){ c click-at "$((MX + 150))" "$((MY + 7))" >/dev/null; w 3; }
# NAME: a shot of the open matrix screen, then the hash of its "Running Jobs: N" line.
eae_jobs_hash(){ shot "$1" >/dev/null; eae_crop_hash "$EVIDENCE_STEM-$1.png" "$GUI_W" "$((MX + 80))" "$((MY + 19))" "$((MX + 168))" "$((MY + 28))"; }
eae_toggle(){ c click-at "$((MX - 10))" "$((MY + 36))" >/dev/null; w 5; }
eae_cancel(){ c click-at "$((MX - 10))" "$((MY + 16))" >/dev/null; }
eae_idle(){ ae2say ae2debug eta | grep -q "No crafting CPU" && echo idle || echo busy; }
# ITEM AMOUNT: plans at the 3c network and prints the finished plan line.
eae_plan(){ plan_begin 41 100 19 "$1" "$2" >/dev/null; plan_wait 41 100 19 200; }
eae_start(){ ae2say ae2debug plan 41 100 19 start; }
# Waits until no CPU has a job and prints the game ticks that took since T0.
eae_finish(){
  local t0=$1 i
  for i in $(seq 1 300); do [ "$(eae_idle)" = idle ] && break; w 1; done
  echo $(($(gametime) - t0))
}
# OUTPUT: the matrix pushes of that output in the debug log, as "count|cards-ticks kinds|crafter positions|distinct threads|highest thread".
eae_pushes(){
  python3 - "$GAME_DIR/ae2-debug.log" "$1" <<'PY'
import re, sys
rows = []
for line in open(sys.argv[1]):
    m = re.match(r"push (\S+) to the assembler at \S+ (\[[^\]]*\]) thread (\d+) from \[[^\]]*\], (\d+) cards, (\d+) ticks", line)
    if m and m.group(1) == sys.argv[2]:
        rows.append(m.groups()[1:])
print("%d|%s|%d|%d|%d" % (len(rows), ",".join(sorted({"%s-%s" % (r[2], r[3]) for r in rows})), len({r[0] for r in rows}),
    len({(r[0], r[1]) for r in rows}), max((int(r[1]) for r in rows), default=-1)))
PY
}
eae_log_reset(){ : > "$GAME_DIR/ae2-debug.log"; }
# OUTPUT: "pushes|distinct threads" of that output in the debug log.
eae_pushed(){ eae_pushes "$1" | cut -d'|' -f1,4; }
touch "$GAME_DIR/ae2-debug"

section "extendedae: slice 3c fixture: ME network, crafting CPU, pattern access terminal"
me_network 40 100 18
cmd "fill 37 100 20 40 102 23 ae2:crafting_accelerator"
cmd "setblock 37 100 23 ae2:64k_crafting_storage"
eae_bus_cell 41 100 21 "1=ae2:pattern_access_terminal"
for x in 42 43 44 45; do cmd "setblock $x 100 21 ae2:fluix_glass_cable"; done
for z in 22 23 24 25; do cmd "setblock 45 100 $z ae2:fluix_glass_cable"; done
for z in $(seq 24 35); do cmd "setblock 37 100 $z ae2:fluix_glass_cable"; done
for x in $(seq 38 53); do cmd "setblock $x 100 35 ae2:fluix_glass_cable"; done
w 40
me_online "the 3c crafting CPU is online" 40 100 20
me_online "the 3c pattern access terminal is online" 41 100 21 1
CH0=$(eae_channels)

section "extendedae: slice 3c boxes that do not form"
eae_matrix 40 100 36 3 3 3 north pattern
eae_matrix 45 100 36 3 3 4 north crafter
eae_matrix 50 100 36 8 3 4 north pattern crafter
w 40
same "a 3x3x3 box does not form: 27 blocks, none formed or powered" "$(eae_box 40 100 36 3 3 3 | cut -d' ' -f1-3)" "27 0 0"
same "a 3x3x4 box with no pattern core does not form" "$(eae_box 45 100 36 3 3 4 | cut -d' ' -f1-3)" "36 0 0"
same "an 8x3x4 box (edge over 7) does not form" "$(eae_box 50 100 36 8 3 4 | cut -d' ' -f1-3)" "96 0 0"
me_offline "an unformed frame beside a powered cable is on no network" 40 100 36
me_offline "an unformed wall beside a powered cable is on no network" 41 101 36
same "the unformed boxes take no channel" "$(eae_channels)" "$CH0"
eae_stand 41.5 100 33.5; c look-at block 41 101 36 >/dev/null; w 3; c interact 41 101 36 >/dev/null; w 10
same "using an unformed block opens no screen" "$(eae_screen)" playing
c close >/dev/null; w 3
c fill 40 100 36 57 102 39 minecraft:air >/dev/null; w 10

section "extendedae: slice 3c a 3x3x4 matrix forms on one channel"
eae_matrix 45 100 26 3 3 4 west pattern crafter
w 40
read -r TOTAL FORMED POWERED BAD <<< "$(eae_box 45 100 26 3 3 4)"
same "all 36 blocks are formed and powered" "$TOTAL $FORMED $POWERED" "36 36 36"
same "frame shapes: edge middles are columns along their edge, corners are blocks" "$BAD" 0
check "an x edge middle is column_x" "$(c block 46 100 26)" "shape=column_x"
check "a y edge middle is column_y" "$(c block 45 101 26)" "shape=column_y"
check "a z edge middle is column_z" "$(c block 45 100 27)" "shape=column_z"
me_online "the near corner is online" 45 100 26
me_online "the far corner is online" 47 102 29
same "the whole matrix takes exactly one channel" "$(($(eae_channels) - CH0))" 1
eae_from_north 46 100 26; c tp 42.5 100 28.0 >/dev/null; w 5; c look-at 45 101.5 28.0 >/dev/null; w 10
shot eae3c-glass
GUI_W=$(eae_gui_width)
read -r _ MAGENTA <<< "$(eae_pixels "$EVIDENCE_STEM-eae3c-glass.png" "$GUI_W" 60 20 440 260)"
same "the formed matrix draws no missing-texture pixels" "$MAGENTA" 0

section "extendedae: slice 3c matrix menu"
eae_mtx_a
GUI_W=$(eae_gui_width)
same "using a glass block opens a container screen" "$(eae_screen)" container
same "it is the 195x199 matrix screen, centred" "$MX $MY" "$(c ui | python3 -c 'import json, sys; w, h = json.load(sys.stdin)["gui_size"]; print(int((w - 195) // 2), int((h - 199) // 2))')"
eae_mtx_park
shot eae3c-menu-empty
check "slot 0 and slot 35 are drawn empty (4 rows of 9)" "$(eae_mtx_look eae3c-menu-empty 0 0) / $(eae_mtx_look eae3c-menu-empty 3 8)" "^plain 0 / plain 0$"
c close >/dev/null; w 3
AT="$MX $MY"
eae_mtx_open 46 101 26 46.5 23.5
same "a wall block opens the same menu" "$(eae_screen) $MX $MY" "container $AT"
c close >/dev/null; w 3
eae_mtx_open 45 102 26 42.5 26.5
same "a frame block opens it too" "$(eae_screen)" container
c close >/dev/null; w 3

section "extendedae: slice 3c patterns in by hopper and by hand"
STICK=$(eae_pattern ae2:crafting_pattern "1*minecraft:oak_planks 1*minecraft:oak_planks" "4*minecraft:stick")
BIRCH=$(eae_pattern ae2:crafting_pattern "1*minecraft:birch_planks" "1*minecraft:birch_button")
PROC=$(eae_pattern ae2:processing_pattern "1*minecraft:oak_log" "4*minecraft:oak_planks")
cmd "setblock 46 103 27 minecraft:hopper[facing=down]"
cmd "item replace block 46 103 27 container.0 with $PROC"
cmd "item replace block 46 103 27 container.1 with $STICK"
w 60
same "the hopper's crafting pattern lands in core slot 0" "$(eae_core_slots 46 101 27)" 0
check "and it is the stick pattern" "$(ae2say data get block 46 101 27)" '4\*minecraft:stick'
same "the processing pattern stays in the hopper" "$(eae_slot 46 103 27 0)" "ae2:processing_pattern x1"
cmd "setblock 46 103 27 minecraft:air"; cmd "kill @e[type=minecraft:item]"; cmd "clear @s"
cmd "item replace entity @s hotbar.0 with $BIRCH"
cmd "item replace entity @s hotbar.1 with $PROC"
w 3
eae_mtx_a
c click-slot 0 >/dev/null; w 3; c click-at $(eae_mtx_slot 0 1) >/dev/null; w 8
same "a click puts a carried crafting pattern into core slot 1" "$(eae_core_slots 46 101 27)" "0 1"
c click-slot 1 >/dev/null; w 3; c click-at $(eae_mtx_slot 0 2) >/dev/null; w 8
same "a click with a processing pattern is refused" "$(eae_core_slots 46 101 27)" "0 1"
c click-slot 1 >/dev/null; w 3
c click-slot 1 shift >/dev/null; w 8
same "shift-clicking the processing pattern in the inventory moves nothing into the matrix" "$(eae_core_slots 46 101 27)" "0 1"
c key shift down >/dev/null; w 2; c click-at $(eae_mtx_slot 0 1) >/dev/null; w 3; c key shift up >/dev/null; w 8
same "shift-clicking core slot 1 takes the pattern out" "$(eae_core_slots 46 101 27)" 0
same "and into the inventory" "$(eae_have ae2:crafting_pattern)" 1
BIRCH_SLOT=$(c inventory | python3 -c '
import json, sys
def walk(v):
    if isinstance(v, dict):
        if v.get("item") == "ae2:crafting_pattern" and "slot" in v:
            yield v["slot"]
        v = list(v.values())
    if isinstance(v, list):
        for x in v:
            yield from walk(x)
print(next(walk(json.load(sys.stdin)), ""))')
echo "  the pattern is in inventory slot ${BIRCH_SLOT:-none}"
c click-slot "${BIRCH_SLOT:-0}" shift >/dev/null; w 8
same "shift-clicking it in the inventory sends it back to the first empty core slot" "$(eae_core_slots 46 101 27)" "0 1"
same "and out of the inventory" "$(eae_have ae2:crafting_pattern)" 0
cmd "clear @s"

section "extendedae: slice 3c matrix menu search"
c close >/dev/null; w 3
eae_mtx_a
c type stick >/dev/null; w 5; eae_mtx_park; shot eae3c-search-stick
check "search 'stick': slot 0 green, the birch button slot dimmed" "$(eae_mtx_look eae3c-search-stick 0 0 | cut -d' ' -f1) $(eae_mtx_look eae3c-search-stick 0 1 | cut -d' ' -f1)" "^green dim$"
c click-at "$((MX + 30))" "$((MY + 22))" right >/dev/null; w 3
c type button >/dev/null; w 5; eae_mtx_park; shot eae3c-search-button
check "right-click clears, and 'button' turns the fills round" "$(eae_mtx_look eae3c-search-button 0 0 | cut -d' ' -f1) $(eae_mtx_look eae3c-search-button 0 1 | cut -d' ' -f1)" "^dim green$"
c click-at "$((MX + 30))" "$((MY + 22))" right >/dev/null; w 3; eae_mtx_park; shot eae3c-search-cleared
check "a cleared search tints nothing" "$(eae_mtx_look eae3c-search-cleared 0 0 | cut -d' ' -f1) $(eae_mtx_look eae3c-search-cleared 0 1 | cut -d' ' -f1)" "^plain plain$"

section "extendedae: slice 3c show or hide in the pattern access terminal"
RED_SHOWN=$(eae_box_red "$EVIDENCE_STEM-eae3c-search-cleared.png" "$GUI_W" "$((MX - 18))" "$((MY + 28))" "$((MX - 2))" "$((MY + 44))")
same "while shown the toggle draws the show icon, not the crossed-out one (red pixels)" "$RED_SHOWN" 0
eae_toggle; eae_mtx_park; shot eae3c-menu-hidden
check "the toggle writes the hide flag on the pattern core" "$(ae2say data get block 46 101 27)" 'pat_hide: 1L'
RED_HIDDEN=$(eae_box_red "$EVIDENCE_STEM-eae3c-menu-hidden.png" "$GUI_W" "$((MX - 18))" "$((MY + 28))" "$((MX - 2))" "$((MY + 44))")
if [ "$RED_HIDDEN" -gt 50 ]; then ok "while hidden the toggle draws the crossed-out icon"; else no "while hidden the toggle draws the crossed-out icon" "red=$RED_HIDDEN"; fi
c close >/dev/null; w 3
# NAME: opens the terminal, shoots it, and sets AX AY and TINK0 TINK1 (ink of the first two slots under the group header).
eae_term(){
  eae_open_up 41 100 21
  read -r AX AY _ <<< "$(eae_pat_geom ae2)"
  shot "$1" >/dev/null
  read -r _ TINK0 <<< "$(eae_slot_look "$EVIDENCE_STEM-$1.png" "$GUI_W" "$((AX + 8))" "$((AY + 36))")"
  read -r _ TINK1 <<< "$(eae_slot_look "$EVIDENCE_STEM-$1.png" "$GUI_W" "$((AX + 26))" "$((AY + 36))")"
}
eae_term eae3c-terminal-hidden
if [ "$TINK0" -lt 5 ] && [ "$TINK1" -lt 5 ]; then ok "the hidden pattern core is not listed in the terminal"; else no "the hidden pattern core is not listed" "ink=$TINK0 $TINK1"; fi
c close >/dev/null; w 3
eae_mtx_a; eae_toggle
check "toggling again clears the hide flag" "$(ae2say data get block 46 101 27)" 'pat_hide: 0L'
c close >/dev/null; w 3
eae_term eae3c-terminal-shown
if [ "$TINK0" -gt 40 ] && [ "$TINK1" -gt 40 ]; then ok "the terminal lists the pattern core's patterns under its group"; else no "the terminal lists the pattern core's patterns" "ink=$TINK0 $TINK1"; fi
c click-at "$((AX + 16))" "$((AY + 44))" >/dev/null; w 8
same "a click in the terminal takes the pattern out of the core" "$(eae_core_slots 46 101 27)" 1
c click-at "$((AX + 16))" "$((AY + 44))" >/dev/null; w 8
same "and a second click puts it back" "$(eae_core_slots 46 101 27)" "0 1"
cmd "item replace entity @s hotbar.0 with $PROC"; w 3
c click-slot 0 >/dev/null; w 3; c click-at "$((AX + 52))" "$((AY + 44))" >/dev/null; w 8
same "the terminal refuses a processing pattern in a core slot" "$(eae_core_slots 46 101 27)" "0 1"
c click-slot 0 >/dev/null; w 3; c close >/dev/null; w 3; cmd "clear @s"

section "extendedae: slice 3c crafting with no speed cores: 8 threads, 5 ticks, CPU ETA"
for _ in 1 2 3 4; do me_insert minecraft:oak_planks 64 || no "oak planks went into storage" "$(me_iface_items)"; done
check "the plan for 512 sticks is complete" "$(eae_plan minecraft:stick 512)" "simulation=0"
eae_log_reset
T0=$(gametime)
check "the job starts" "$(eae_start)" "^started "
ETA=$(ae2say ae2debug eta)
echo "  $ETA"
LEFT=$(echo "$ETA" | sed -n 's/.* left \([0-9.]*\)s stall \([0-9]*\) .*/\1 \2/p')
same "the CPU's ETA is real time over the craft cores (1.5 to 5 s for 128 crafts, not stalled)" "$(python3 -c 'import sys; w = sys.argv[1].split(); print("yes" if len(w) == 2 and 1.5 <= float(w[0]) <= 5 and w[1] == "0" else "no")' "$LEFT")" yes
TOOK=$(eae_finish "$T0")
echo "  512 sticks took $TOOK ticks"
same "128 crafts all ran at 0 cards and 5 ticks on the one craft core, on threads 0..7" "$(eae_pushes minecraft:stick)" "128|0-5|1|8|7"
same "128 crafts on 8 threads of 5 ticks take at least 80 ticks and under 130" "$([ "$TOOK" -ge 80 ] && [ "$TOOK" -lt 130 ] && echo yes || echo no)" yes
same "the network holds the sticks (a full stack read)" "$(me_count minecraft:stick)" 64
same "and the planks are used up" "$(me_count minecraft:oak_planks)" 0

section "extendedae: slice 3c Running Jobs"
# NAME KNOWN...: "changed" once the Running Jobs line differs from every KNOWN hash; the menu view is sent every 5 ticks.
eae_jobs_changed(){
  local h k name=$1; shift
  h=$(eae_jobs_hash "$name")
  for k in "$@"; do [ "$h" = "$k" ] && { echo same; return; }; done
  echo changed
}
me_insert minecraft:oak_planks 64 || no "oak planks went into storage" "$(me_iface_items)"
check "the plan for 128 sticks is complete" "$(eae_plan minecraft:stick 128)" "simulation=0"
eae_mtx_a; eae_mtx_park
JOBS0=$(eae_jobs_hash eae3c-jobs-idle)
cmd "tick rate 1"
check "the job starts" "$(eae_start)" "^started "
eventually "Running Jobs changes while crafts run (see eae3c-jobs-running)" 8 1 "^changed$" eae_jobs_changed eae3c-jobs-running "$JOBS0"
JOBS8=$(eae_jobs_hash eae3c-jobs-running)
cmd "tick rate 20"
eventually "the sticks finish" 20 10 "^idle$" eae_idle
w 10
same "and Running Jobs returns to 0" "$(eae_jobs_hash eae3c-jobs-done)" "$JOBS0"
c close >/dev/null; w 3

section "extendedae: slice 3c cancel returns the ingredients"
me_insert minecraft:birch_planks 8 || no "birch planks went into storage" "$(me_iface_items)"
check "the plan for 8 birch buttons is complete" "$(eae_plan minecraft:birch_button 8)" "simulation=0"
eae_mtx_a; eae_mtx_park
cmd "tick rate 1"
eae_log_reset
check "the job starts" "$(eae_start)" "^started "
eventually "all 8 crafts are in flight at once" 8 1 "^8|8$" eae_pushed minecraft:birch_button
eae_cancel; w 2
cmd "tick rate 20"
eae_mtx_park; w 20
same "after the cancel button Running Jobs is 0" "$(eae_jobs_hash eae3c-cancel-after)" "$JOBS0"
c close >/dev/null; w 40
check "the CPU still waits for the 8 buttons that were cancelled" "$(ae2say ae2debug eta)" 'owed \["minecraft:birch_buttonx8"\]'
same "the 8 birch planks are back in the network" "$(me_count minecraft:birch_planks)" 8
same "and no button was made" "$(me_count minecraft:birch_button)" 0
me_insert minecraft:birch_button 8 || no "birch buttons went into storage" "$(me_iface_items)"
eventually "the waiting CPU takes the buttons inserted by hand and ends the job" 10 10 "^idle$" eae_idle

section "extendedae: slice 3c break and re-form"
cmd "setblock 45 102 27 minecraft:air"; w 30
same "without one edge frame all 35 blocks left are unformed and unpowered" "$(eae_box 45 100 26 3 3 4 | cut -d' ' -f1-3)" "35 0 0"
same "the channel is released" "$(eae_channels)" "$CH0"
me_offline "a block of the broken matrix is on no network" 47 102 29
same "the pattern core keeps its patterns" "$(eae_core_slots 46 101 27)" "0 1"
eae_stand 43.5 100 27.5; c look-at block 45 101 27 >/dev/null; w 3; c interact 45 101 27 >/dev/null; w 10
same "the broken matrix opens no menu" "$(eae_screen)" playing
c close >/dev/null; w 3
hand extendedae:assembler_matrix_frame; w 3
eae_stand 43.5 100 27.5; c place 45 102 27 >/dev/null; w 30
check "a frame placed by hand into the edge takes column_z" "$(c block 45 102 27)" "shape=column_z"
same "and the matrix is formed and powered again" "$(eae_box 45 100 26 3 3 4)" "36 36 36 0"
same "on one channel again" "$(($(eae_channels) - CH0))" 1
cmd "clear @s"; cmd "kill @e[type=minecraft:item]"
cmd "setblock 45 101 27 minecraft:air"; cmd "gamemode survival"; w 10
eae_stand 43.5 100 27.5
DROPS=$(c break 46 101 27 --timeout 30 | python3 -c 'import json, sys; print(" ".join("%s x%d" % kv for kv in sorted(json.load(sys.stdin).get("drops", {}).items())))')
same "breaking the pattern core drops it and its two patterns" "$DROPS" "ae2:crafting_pattern x2 extendedae:assembler_matrix_pattern x1"
cmd "gamemode creative"; cmd "clear @s"; cmd "kill @e[type=minecraft:item]"
cmd "setblock 45 101 27 extendedae:assembler_matrix_glass"
cmd "setblock 46 101 27 extendedae:assembler_matrix_pattern"
w 20
cmd "item replace block 46 101 27 container.0 with $STICK"
cmd "item replace block 46 101 27 container.1 with $BIRCH"
w 30
same "rebuilt, the matrix forms again" "$(eae_box 45 100 26 3 3 4)" "36 36 36 0"

section "extendedae: slice 3c one speed core: 4 ticks a craft"
for x in $(seq 46 54); do cmd "setblock $x 100 25 ae2:fluix_glass_cable"; done
eae_matrix 49 100 26 3 3 5 west pattern crafter speed
w 40
same "the 3x3x5 matrix forms" "$(eae_box 49 100 26 3 3 5)" "45 45 45 0"
same "two matrices take two channels" "$(($(eae_channels) - CH0))" 2
cmd "item replace block 50 101 27 container.0 with $(eae_pattern ae2:crafting_pattern "1*minecraft:oak_planks 1*minecraft:oak_planks 1*minecraft:oak_planks 1*minecraft:oak_planks" "1*minecraft:crafting_table")"
w 30
for _ in 1 2; do me_insert minecraft:oak_planks 64 || no "oak planks went into storage" "$(me_iface_items)"; done
check "the plan for 32 crafting tables is complete" "$(eae_plan minecraft:crafting_table 32)" "simulation=0"
eae_log_reset
T0=$(gametime)
check "the job starts" "$(eae_start)" "^started "
TOOK=$(eae_finish "$T0")
echo "  32 crafts with 1 speed core took $TOOK ticks"
same "32 crafts ran at 1 card and 4 ticks" "$(eae_pushes minecraft:crafting_table)" "32|1-4|1|8|7"
same "the network holds the 32 crafting tables" "$(me_count minecraft:crafting_table)" 32

section "extendedae: slice 3c 5x5x5: 23 speed cores cap at 5, two craft cores run 16 jobs"
eae_matrix 54 100 26 5 5 5 north pattern pattern crafter crafter speed
w 60
same "the 5x5x5 matrix forms" "$(eae_box 54 100 26 5 5 5)" "125 125 125 0"
same "three matrices take three channels" "$(($(eae_channels) - CH0))" 3
cmd "item replace block 55 101 27 container.0 with $(eae_pattern ae2:crafting_pattern "1*minecraft:oak_planks" "1*minecraft:oak_button")"
cmd "item replace block 56 101 27 container.0 with $(eae_pattern ae2:crafting_pattern "1*minecraft:oak_planks 1*minecraft:oak_planks" "1*minecraft:oak_pressure_plate")"
cmd "item replace block 56 101 27 container.35 with $(eae_pattern ae2:crafting_pattern "1*minecraft:jungle_planks" "1*minecraft:jungle_button")"
w 30
for _ in 1 2 3 4; do me_insert minecraft:oak_planks 64 || no "oak planks went into storage" "$(me_iface_items)"; done
check "the plan for 256 oak buttons is complete" "$(eae_plan minecraft:oak_button 256)" "simulation=0"
eae_mtx_open 56 102 26 56.5 23.5
eae_mtx_park
cmd "tick rate 1"
eae_log_reset
check "the job starts" "$(eae_start)" "^started "
eventually "Running Jobs shows a third value with two craft cores (see eae3c-jobs-16)" 8 1 "^changed$" eae_jobs_changed eae3c-jobs-16 "$JOBS0" "$JOBS8"
cmd "tick rate 20"
eventually "the 256 crafts finish" 20 10 "^idle$" eae_idle
same "all ran at 5 cards and 1 tick, on 16 threads over the two craft cores" "$(eae_pushes minecraft:oak_button)" "256|5-1|2|16|7"
same "the network holds the oak buttons (a full stack read)" "$(me_count minecraft:oak_button)" 64

section "extendedae: slice 3c two pattern cores: 8 rows, scroll and search"
c close >/dev/null; w 3
eae_mtx_open 56 102 26 56.5 23.5
eae_mtx_park; shot eae3c-scroll-top
read -r _ TOP00 <<< "$(eae_mtx_look eae3c-scroll-top 0 0)"
read -r _ TOP38 <<< "$(eae_mtx_look eae3c-scroll-top 3 8)"
if [ "$TOP00" -gt 40 ] && [ "$TOP38" -lt 5 ]; then ok "at the top the first core's slot 0 is drawn and its slot 35 is empty"; else no "the first core's rows are at the top" "ink=$TOP00 $TOP38"; fi
for _ in 1 2; do c scroll-at "$((MX + 90))" "$((MY + 60))" -1 >/dev/null; done; w 3
shot eae3c-scroll-bottom
read -r _ BOT00 <<< "$(eae_mtx_look eae3c-scroll-bottom 0 0)"
read -r _ BOT38 <<< "$(eae_mtx_look eae3c-scroll-bottom 3 8)"
if [ "$BOT00" -gt 40 ] && [ "$BOT38" -gt 40 ]; then ok "scrolled down, the second core's slot 0 and slot 35 are drawn"; else no "scrolling shows the second core" "ink=$BOT00 $BOT38"; fi
c click-at "$((MX + 30))" "$((MY + 22))" >/dev/null; c type plate >/dev/null; w 5
for _ in 1 2; do c scroll-at "$((MX + 90))" "$((MY + 60))" -1 >/dev/null; done; w 3
shot eae3c-search-plate
check "search 'plate' over two cores: the plate pattern is green, the jungle button dimmed" "$(eae_mtx_look eae3c-search-plate 0 0 | cut -d' ' -f1) $(eae_mtx_look eae3c-search-plate 3 8 | cut -d' ' -f1)" "^green dim$"
eae_toggle
check "hiding sets the flag on the first pattern core" "$(ae2say data get block 55 101 27)" 'pat_hide: 1L'
check "and on the second" "$(ae2say data get block 56 101 27)" 'pat_hide: 1L'
c close >/dev/null; w 3

section "extendedae: slice 3c state persists across kit_relaunch"
kit_relaunch
c tp 44 104 24 >/dev/null; w 100
me_online "after the restart the 3x3x4 matrix is back on the network" 47 102 29
same "after the restart the 3x3x4 matrix is formed, powered and shaped" "$(eae_box 45 100 26 3 3 4)" "36 36 36 0"
same "after the restart the 5x5x5 matrix is formed and powered" "$(eae_box 54 100 26 5 5 5)" "125 125 125 0"
same "after the restart the matrices still take one channel each" "$(($(eae_channels) - CH0))" 3
same "after the restart the 3x3x4 core keeps its patterns" "$(eae_core_slots 46 101 27)" "0 1"
same "after the restart the second large core keeps slots 0 and 35" "$(eae_core_slots 56 101 27)" "0 35"
check "after the restart the hide flag stays on" "$(ae2say data get block 56 101 27)" 'pat_hide: 1L'
touch "$GAME_DIR/ae2-debug"
me_insert minecraft:birch_planks 4 || no "birch planks went into storage" "$(me_iface_items)"
BUTTONS=$(me_count minecraft:birch_button)
eventually "after the restart the matrix pattern is planned again" 10 10 "simulation=0" eae_plan minecraft:birch_button 8
check "and the job starts" "$(eae_start)" "^started "
eventually "and finishes" 20 10 "^idle$" eae_idle
eventually "after the restart the matrix crafted 8 more buttons" 5 20 "^$((BUTTONS + 8))$" me_count minecraft:birch_button
rm -f "$GAME_DIR/ae2-debug" "$GAME_DIR/ae2-debug.log"

section "extendedae: slice 3 (remaining 1.20.1-forge features)"
skip "slice 3c to 3e: remaining 1.20.1-forge features, one check each as PARITY.md lists them"

# ---- Slices 3d and 3e: their own pad at x 96..146, away from the slice 1 and 2 fixtures.
# SHOT GUIW X Y RRGGBB: the line of the game's bitmap font drawn at GUI point X Y in that colour, read glyph by glyph.
eae_text(){
  python3 - "$RESOURCES/assets/minecraft/textures/font/ascii.png" "$@" <<'PY'
import sys
from PIL import Image
font = Image.open(sys.argv[1]).convert("RGBA")
im = Image.open(sys.argv[2]).convert("RGB")
k = im.width / float(sys.argv[3]); x0, y0 = int(float(sys.argv[4])), int(float(sys.argv[5]))
want = tuple(bytes.fromhex(sys.argv[6]))
glyphs = {}
for code in range(33, 127):
    cx, cy = code % 16 * 8, code // 16 * 8
    cols = [tuple(font.getpixel((cx + x, cy + y))[3] > 0 for y in range(8)) for x in range(8)]
    while cols and not any(cols[-1]): cols.pop()
    glyphs[chr(code)] = cols
def column(x):
    px = []
    for y in range(8):
        sx, sy = int((x + 0.5) * k), int((y0 + y + 0.5) * k)
        px.append(sx < im.width and sy < im.height and all(abs(a - b) <= 8 for a, b in zip(im.getpixel((sx, sy)), want)))
    return tuple(px)
out, x, blank = "", x0, 0
while blank < 3 and x < x0 + 260:
    if not any(column(x)):
        x += 4; blank += 1; continue
    best = None
    for ch, cols in glyphs.items():
        if all(column(x + i) == c for i, c in enumerate(cols)) and not any(column(x + len(cols))):
            if best is None or len(cols) > len(glyphs[best]): best = ch
    if best is None:
        out += "?"; x += 1; blank = 0; continue
    out += " " * (blank if out else 0) + best; blank = 0
    x += len(glyphs[best]) + 1
print(out)
PY
}
# IX IY: sets OX OY to the open screen's origin, from where its first inventory slot (declared at IX IY) was drawn.
eae_origin(){
  read -r OX OY <<< "$(c ui | python3 -c '
import json, sys
w = next((w for w in json.load(sys.stdin)["widgets"] if w["id"] == "slot-9"), None)
print(int(w["bounds"][0]) - int(sys.argv[1]), int(w["bounds"][1]) - int(sys.argv[2])) if w else print(0, 0)' "$1" "$2")"
}
# SHOT DX DY: the dark text drawn at that point of the open screen in the screenshot SHOT.
eae_line_at(){ eae_text "$EVIDENCE_STEM-$1.png" "$(eae_gui_width)" "$((OX + $2))" "$((OY + $3))" 404040; }
eae_bar(){ c messages 1 | python3 -c 'import json, sys; print(json.load(sys.stdin).get("actionbar") or "")'; }
# DX DY [right]: clicks the open screen at that offset from its origin; with no screen found, nothing (a world click breaks).
eae_click(){ [ "$OX" -gt 0 ] || return 1; c click-at "$((OX + $1))" "$((OY + $2))" ${3:-} >/dev/null; w 8; }
# N [right]: clicks the middle of the open menu's container slot N.
eae_at(){ local x y; read -r x y <<< "$(eae_widget "$1")"; c click-at "$((x + 8))" "$((y + 8))" ${2:-} >/dev/null; w 6; }
# HOTBAR N: puts the whole hotbar stack into container slot N.
eae_put(){ c click-slot "$1" >/dev/null; w 2; eae_at "$2"; }
# HOTBAR N: puts one of the hotbar stack into container slot N and the rest back.
eae_put_one(){ c click-slot "$1" >/dev/null; w 2; eae_at "$2" right; c click-slot "$1" >/dev/null; w 4; }
# The open screen's occupied slots as "slot=item*count" words, then "carried=item*count" or "carried=-".
eae_inv(){
  c screen | python3 -c '
import json, sys
d = json.load(sys.stdin)
words = ["%d=%s*%d" % (s["slot"], s["item"], s.get("count", 1)) for s in d.get("slots", []) if s["item"]]
h = d.get("carried")
print(" ".join(words + ["carried=%s" % ("%s*%d" % (h["item"], h["count"]) if h else "-")]))'
}
# The custom data and components of the held stack, or of inventory slot SLOT.
eae_held(){ ae2say data get entity @s SelectedItem.components; }
eae_inv_data(){ ae2say data get entity @s "Inventory[{Slot:${1}b}].components"; }
eae_hotbar_clear(){ local i; for i in 0 1 2 3 4 5 6 7 8; do cmd "item replace entity @s hotbar.$i with minecraft:air"; done; w 3; }
# SLOT ITEM [COUNT]
eae_give(){ cmd "item replace entity @s hotbar.$1 with $2 ${3:-1}"; w 3; }
# HOTBAR INVENTORY: moves a stack out of the hotbar into the inventory, where later steps leave it alone.
eae_stash(){ cmd "item replace entity @s inventory.$2 from entity @s hotbar.$1"; cmd "item replace entity @s hotbar.$1 with minecraft:air"; w 3; }
# X Y Z: stands 2 blocks south of a block and uses the held item on it.
eae_use_at(){ eae_stand "$1.5" "$2" "$(($3 + 2)).5"; c look-at block "$1" "$2" "$3" >/dev/null; w 3; c interact "$1" "$2" "$3" >/dev/null; w 8; }
# X Y Z: the same with an empty hand, to open the block's screen.
eae_open_at(){ c close >/dev/null; c select 9 >/dev/null; w 2; eae_use_at "$@"; w 8; }
eae_use_air(){ c look 0 -80 >/dev/null; w 2; c use-item >/dev/null; w 10; }
eae_sneak_air(){ c look 0 -80 >/dev/null; c key shift down >/dev/null; w 5; c use-item >/dev/null; w 8; c key shift up >/dev/null; w 3; }
eae_grid(){ me_node "$@" | grep -o 'grid=[0-9]*' || echo none; }
eae_is(){ ae2say execute if block "$@"; }
# "Test failed" when no item lies within 8 blocks of the player.
eae_dropped(){ ae2say "execute if entity @e[type=item,distance=..8]"; }
eae_break(){ c break "$@" | python3 -c 'import json, sys; d = json.load(sys.stdin); print(" ".join("%s*%d" % kv for kv in sorted((d.get("drops") or {}).items())) or "nothing")'; }
# PATH_X PATH_Y PATH_Z: "key amount" pairs of an oversize interface's stock, in slot order.
eae_stock(){ ae2say data get block "$@" oversize | python3 -c 'import re, sys; print(" ".join("%s:%s" % (k, a) for a, k in re.findall(r"amount: (\d+)L, key: \"([^\"|]+)", sys.stdin.read())))'; }
# The extended terminal's origin x and its crafting part's top, from the grid's first slot N.
eae_ct_geom(){ local x y; read -r x y <<< "$(eae_widget "$1")"; CT_GRID=$1; OX=$((x - 37)); CT_TOP=$((y - 16)); OY=$((CT_TOP - 71)); }
eae_ct_cell(){ eae_at "$((CT_GRID + $1))" ${2:-}; }
eae_ct_tab(){ c click-at "$((OX + 182))" "$((CT_TOP + 20 * $1 + 9))" >/dev/null; w 10; }
eae_ct_result(){ c click-at "$((OX + 139))" "$((CT_TOP + 42))" >/dev/null; w 10; }
eae_ct_choice(){ c click-at "$((OX + 102 + 18 * $1))" "$((CT_TOP + 64))" >/dev/null; w 10; }
eae_ct_part(){ ae2say data get block 98 100 2 p3; }
eae_ct_open(){ c close >/dev/null; c select 9 >/dev/null; eae_stand 98.5 100 4.5; c look-at 98.5 100.5 2.7 >/dev/null; w 3; c interact 98 100 2 south >/dev/null; w 20; eae_ct_geom 55; }
eae_levels(){ ae2result "xp query @s levels"; }
eae_mod_open(){ c close >/dev/null; w 5; eae_stand 108.5 100 16.5; c select extendedae:pattern_modifier >/dev/null; w 3; eae_use_air; w 10; eae_origin 8 110; }

section "extendedae: slice 3d fixture: network A and the controller-less network B"
c close >/dev/null; cmd "gamemode creative"; eae_hotbar_clear
pad 96 -4 124 20 100; pad 132 -4 146 14 100
c tp 104 101 8 >/dev/null; w 40
me_network 100 100 0
cmd "setblock 138 100 0 ae2:creative_energy_cell"; cmd "setblock 137 100 0 ae2:drive"; cmd "setblock 136 100 0 ae2:interface"
cmd "setblock 137 100 1 ae2:fluix_glass_cable"; cmd "setblock 137 100 2 ae2:fluix_glass_cable"
cmd "item replace block 137 100 0 container.0 with ae2:item_storage_cell_1k"
cmd "data merge block 137 100 0 {priority:10}"
w 20
c container 136 100 0 diamond 64 >/dev/null; w 40
me_online "network A is online" 101 100 2
me_online "network B is online" 137 100 2
cmd "setblock 101 100 3 extendedae:wireless_connect"; cmd "setblock 137 100 3 extendedae:wireless_connect"; w 20
same "before pairing, A holds none of B's diamonds" "$(me_count minecraft:diamond)" 0

section "extendedae: slice 3d wireless connector pair"
eae_hotbar_clear; eae_give 0 extendedae:wireless_tool; c select 1 >/dev/null
eae_use_at 101 100 3
same "the wireless tool binds the first connector" "$(eae_bar)" "Bound to X: 101, Y: 100, Z: 3"
check "the tool carries the bound position" "$(eae_held)" 'bind: {[^}]*pos: \[I; 101, 100, 3\]'
check "and a frequency" "$(eae_held)" 'freq: -\?[0-9]\+L'
eae_use_at 137 100 3
same "using it on the second connector connects them" "$(eae_bar)" "Connected to X: 101, Y: 100, Z: 3"
nocheck "and clears the tool" "$(eae_held)" 'bind'
eventually "the first connector turns connected" 10 10 "Test passed" eae_is 101 100 3 'extendedae:wireless_connect[connected=true]'
eventually "the second connector turns connected" 10 10 "Test passed" eae_is 137 100 3 'extendedae:wireless_connect[connected=true]'
check "the connector keeps its link frequency" "$(ae2say data get block 101 100 3)" 'freq: -\?[0-9]\+L'
same "the two networks are one grid" "$(eae_grid 137 100 2)" "$(eae_grid 101 100 2)"
same "A's terminal side sees B's 64 diamonds" "$(me_count minecraft:diamond)" 64
cmd "gamemode creative"; eae_hotbar_clear
eae_open_at 101 100 3; eae_origin 8 169; shot connector
same "the connector screen title" "$(eae_line_at connector 8 6)" "ME Wireless Connector"
same "its status is Working" "$(eae_line_at connector 8 20)" "Status: Working"
same "its power for 36 blocks" "$(eae_line_at connector 8 32)" "Power Usage: 129.01 AE/t"
check "its channels are out of 32" "$(eae_line_at connector 8 44)" '^Channel: [0-9]*/32$'
same "its screen names the other end" "$(eae_line_at connector 8 56)" "Position X: 137, Y: 100, Z: 3"
eae_give 0 ae2:speed_card; eae_give 1 ae2:energy_card 4
c click-slot 0 shift >/dev/null; w 5
check "a speed card is refused" "$(eae_inv)" '\b0=ae2:speed_card\*1'
c click-slot 1 shift >/dev/null; w 30; shot connector-cards
same "four energy cards go into its card slots" "$(eae_inv | grep -o '10000[0-3]=ae2:energy_card' | wc -l)" 4
same "and bring the power down" "$(eae_line_at connector-cards 8 32)" "Power Usage: 77.40 AE/t"
eae_click -10 16
check "the highlight button points at the other connector" "$(eae_bar)" 'highlighted at: \[137, 100, 3\].*36 blocks away'
c close >/dev/null

section "extendedae: slice 3d wireless tool failures"
eae_hotbar_clear; eae_give 0 extendedae:wireless_tool; c select 1 >/dev/null
eae_use_at 101 100 3; eae_use_at 101 100 3
same "the same connector twice is refused" "$(eae_bar)" "Can't connect to itself"
cmd "forceload add 1301 3"; cmd "fill 1298 99 1 1304 99 7 minecraft:stone"; cmd "setblock 1301 100 3 extendedae:wireless_connect"; w 20
eae_sneak_air; eae_use_at 101 100 3; eae_use_at 1301 100 3; w 20
[ "$(eae_bar)" = "The Wireless Node is too far" ] || eae_use_at 1301 100 3
same "a connector 1,200 blocks away is out of range" "$(eae_bar)" "The Wireless Node is too far"
cmd "setblock 1301 100 3 minecraft:air"; cmd "forceload remove 1301 3"
eae_sneak_air; eae_use_at 101 100 3
cmd "execute in minecraft:the_nether run forceload add 0 0 16 16"; w 20
cmd "execute in minecraft:the_nether run fill 4 99 4 12 99 12 minecraft:stone"
cmd "execute in minecraft:the_nether run fill 4 100 4 12 103 12 minecraft:air"
cmd "execute in minecraft:the_nether run setblock 8 100 6 extendedae:wireless_connect"
cmd "execute in minecraft:the_nether run tp @s 8.5 100 8.5"; w 60
c look-at block 8 100 6 >/dev/null; w 3; c interact 8 100 6 >/dev/null; w 10
same "a connector in another dimension is refused" "$(eae_bar)" "The Wireless Connectors must in the same dimension"
cmd "execute in minecraft:the_nether run forceload remove all"
cmd "execute in minecraft:overworld run tp @s 101.5 100 5.5"; w 60
eae_sneak_air
same "sneak-use in the air clears the tool" "$(eae_bar)" "The setting is cleared"
cmd "setblock 108 100 6 extendedae:wireless_connect"; cmd "setblock 110 100 6 extendedae:wireless_connect"; w 10
eae_use_at 108 100 6; cmd "setblock 108 100 6 minecraft:air"; w 5; eae_use_at 110 100 6
same "a bound connector that is gone is reported" "$(eae_bar)" "The Wireless Connector is missing"
cmd "setblock 110 100 6 minecraft:air"

section "extendedae: slice 3d breaking one end"
cmd "gamemode creative"; eae_hotbar_clear
eae_stand 137.5 100 5.5; c break 137 100 3 >/dev/null; w 10
eventually "the remaining connector turns off" 10 10 "Test passed" eae_is 101 100 3 'extendedae:wireless_connect[connected=false]'
nocheck "the networks are two grids again" "$(eae_grid 137 100 2)" "^$(eae_grid 101 100 2)\$"
same "A no longer sees B's diamonds" "$(me_count minecraft:diamond)" 0
cmd "gamemode creative"; eae_hotbar_clear
eae_open_at 101 100 3; eae_origin 8 169; shot connector-broken
same "its status is Remote Error" "$(eae_line_at connector-broken 8 20)" "Status: Remote Error"
same "it draws 1 AE/t" "$(eae_line_at connector-broken 8 32)" "Power Usage: 1.00 AE/t"
same "and uses no channel" "$(eae_line_at connector-broken 8 44)" "Channel: 0/32"
c close >/dev/null
cmd "setblock 137 100 3 extendedae:wireless_connect"; w 10
eae_give 0 extendedae:wireless_tool; c select 1 >/dev/null; eae_use_at 101 100 3; eae_use_at 137 100 3
eventually "a replaced connector pairs again" 10 10 "Test passed" eae_is 101 100 3 'extendedae:wireless_connect[connected=true]'

section "extendedae: slice 3d wireless hub and the advanced tool"
eae_hotbar_clear
cmd "setblock 100 100 1 extendedae:wireless_hub"
for i in 0 1 2 3 4 5 6 7 8; do
  cmd "setblock $((106 + 2 * i)) 100 10 extendedae:wireless_connect"; cmd "setblock $((106 + 2 * i)) 100 11 ae2:creative_energy_cell"
done
w 20
eae_give 0 extendedae:wireless_advanced_tool; c select 1 >/dev/null; eae_stand 110.5 100 14.5; eae_use_air
same "the advanced tool starts to add" "$(eae_bar)" "Swapped Mode to: §bAdd"
eae_use_at 106 100 10; eae_use_at 106 100 10
same "a connector is queued only once" "$(eae_bar)" "§4Cant add a duplicate connector"
eae_sneak_air
same "sneak-use in the air empties the queue" "$(eae_bar)" "Cleared all saved connections"
eae_use_at 100 100 1; eae_use_at 100 100 1; eae_use_at 100 100 1
same "the hub can be queued once per port" "$(eae_bar)" "Added to list X: 100, Y: 100, Z: 1"
eae_stand 110.5 100 14.5; eae_use_air
same "the next air use swaps to use" "$(eae_bar)" "Swapped Mode to: §dUse"
for x in 106 108 110; do
  eae_use_at $x 100 10
  same "the connector at $x connects to the hub" "$(eae_bar)" "Connected to X: 100, Y: 100, Z: 1"
done
w 30
HUB=$(ae2say data get block 100 100 1)
for i in 0 1 2; do check "hub port $i holds a link" "$HUB" "freq$i: -\\?[1-9]"; done
same "the first small network joins A" "$(eae_grid 106 100 11)" "$(eae_grid 101 100 2)"
same "the third small network joins A" "$(eae_grid 110 100 11)" "$(eae_grid 101 100 2)"
nocheck "an unlinked one does not" "$(eae_grid 112 100 11)" "^$(eae_grid 101 100 2)\$"
eae_open_at 100 100 1; eae_origin 8 169; shot hub
same "the hub screen title" "$(eae_line_at hub 8 6)" "ME Wireless Hub"
check "its power line" "$(eae_line_at hub 8 18)" '^Power Usage: [0-9.]* AE/t$'
check "its channel line" "$(eae_line_at hub 8 30)" '^Channel: [0-9]*/32$'
eae_click 63 52; w 30
check "the first port's button disconnects it" "$(ae2say data get block 100 100 1)" 'freq0: 0L'
nocheck "that network leaves" "$(eae_grid 106 100 11)" "^$(eae_grid 101 100 2)\$"
eventually "and its connector turns off" 10 10 "Test passed" eae_is 106 100 10 'extendedae:wireless_connect[connected=false]'
c close >/dev/null
c select 1 >/dev/null; eae_stand 110.5 100 14.5; eae_use_air
same "back to adding" "$(eae_bar)" "Swapped Mode to: §bAdd"
for _ in 1 2 3 4 5 6 7; do eae_use_at 100 100 1; done
eae_stand 110.5 100 14.5; eae_use_air
for x in 112 114 116 118 120 122; do eae_use_at $x 100 10; done
w 30
same "six more connectors fill the eight ports" "$(ae2say data get block 100 100 1 | grep -o 'freq[0-7]: -\?[1-9]' | wc -l)" 8
eae_use_at 106 100 10
same "a ninth connection is refused" "$(eae_bar)" "The Wireless Hub has no available ports"
HUB_LINKS=$(ae2say data get block 100 100 1 | grep -o 'freq[0-7]: -\?[0-9]*L' | sort | tr '\n' ' ')
TOOL_DATA=$(eae_held)
check "the advanced tool keeps the entry it could not use" "$TOOL_DATA" '100, 100, 1'
eae_stash 0 1

section "extendedae: slice 3d packing tape and package: a block"
for x in $(seq 102 114); do cmd "setblock $x 100 2 ae2:fluix_glass_cable"; done
cmd "setblock 105 100 3 ae2:pattern_provider"; w 10
put_pattern "105 100 3" 0 "1*minecraft:oak_log" "4*minecraft:oak_planks"
put_pattern "105 100 3" 5 "1*minecraft:birch_log" "4*minecraft:birch_planks"
cmd "data merge block 105 100 3 {priority:7,blocking:1b}"; w 20
cmd "gamemode survival"; eae_hotbar_clear; cmd "kill @e[type=item]"
eae_give 0 extendedae:me_packing_tape; c select 1 >/dev/null
eae_sneak_block x 105 100 3
check "the tape takes the pattern provider away" "$(eae_is 105 100 3 minecraft:air)" "Test passed"
check "the tape wears by one" "$(eae_held)" '"minecraft:damage": 1'
eae_stand 105.5 100 3.5; w 30
same "one package comes of it" "$(eae_have extendedae:package)" 1
check "and no item is left lying" "$(eae_dropped)" "Test failed"
same "no provider item" "$(eae_have ae2:pattern_provider)" 0
same "no loose pattern" "$(eae_have ae2:processing_pattern)" 0
c select extendedae:package >/dev/null; eae_stand 107.5 100 5.5; c look-at 107.5 100.0 3.5 >/dev/null; w 3
c interact 107 99 3 up >/dev/null; w 40
UNPACKED=$(ae2say data get block 107 100 3)
check "the package puts the provider down" "$(eae_is 107 100 3 ae2:pattern_provider)" "Test passed"
check "with its first pattern" "$UNPACKED" 'Slot: 0b, id: "ae2:processing_pattern"'
check "with its second pattern" "$UNPACKED" 'Slot: 5b, id: "ae2:processing_pattern"'
check "with its priority" "$UNPACKED" 'priority: 7'
check "with blocking mode" "$UNPACKED" 'blocking: 1b'
same "and the package is used up" "$(eae_have extendedae:package)" 0
me_online "the unpacked provider joins the grid" 107 100 3
cmd "setblock 104 100 3 ae2:1k_crafting_storage"; w 30
plan_begin 101 100 2 minecraft:oak_planks 4 >/dev/null
check "the grid plans with the unpacked pattern" "$(plan_wait 101 100 2 200)" 'minecraft:oak_log|0|0|:1'
cmd "setblock 104 100 3 minecraft:air"

section "extendedae: slice 3d packing tape and package: a cable part"
me_insert minecraft:cobblestone 64
eae_bus_cell 105 100 3 "4=ae2:cable_interface"
cmd 'data merge block 105 100 3 {p4:{nbt:{ghosts:"minecraft:cobblestone|0|0| 32;;;;;;;;",priority:5}}}'; w 60
check "the interface part stocks 32 cobblestone" "$(ae2say data get block 105 100 3)" 'count: 32.*id: "minecraft:cobblestone"'
c select 1 >/dev/null; cmd "kill @e[type=item]"; eae_sneak_west 105 100 3
nocheck "the tape takes the part off the cable" "$(ae2say data get block 105 100 3)" 'cable_interface'
check "the part's node is gone" "$(me_node 105 100 3 4)" 'no grid'
eae_stand 105.5 100 3.5; w 30
same "one package comes of it" "$(eae_have extendedae:package)" 1
check "and no item is left lying" "$(eae_dropped)" "Test failed"
same "no loose cobblestone" "$(eae_have minecraft:cobblestone)" 0
PACK=$(ae2say data get entity @s 'Inventory[{id:"extendedae:package"}].components')
check "the package holds the part" "$PACK" 'id: "ae2:cable_interface"'
check "its config" "$PACK" 'minecraft:cobblestone|0|0| 32'
check "and its stock" "$PACK" 'count: 32'
cmd 'setblock 107 100 3 minecraft:air'; cmd 'setblock 107 100 3 ae2:cable_bus{cable:"ae2:fluix_glass_cable"}'; cmd "setblock 105 100 3 minecraft:air"; w 10
c select extendedae:package >/dev/null; eae_stand 105.5 100 3.5; c look-at 107.38 100.5 3.5 >/dev/null; w 3
c interact 107 100 3 west >/dev/null; w 60
PART=$(ae2say data get block 107 100 3)
check "the package puts the part on the cable's west side" "$PART" 'p4: {.*ae2:cable_interface'
check "with its config and priority" "$PART" 'priority: 5'
check "and its stock" "$PART" 'count: 32'
me_online "the unpacked part joins the grid" 107 100 3 4
same "the package is used up" "$(eae_have extendedae:package)" 0
same "placing it opens no screen" "$(eae_title)" ""
c close >/dev/null; w 5

section "extendedae: slice 3d packing tape refusals"
cmd "setblock 109 100 3 ae2:charger"; w 10
c select 1 >/dev/null; w 5; cmd "kill @e[type=item]"; TAPE=$(eae_held)
check "the tape in hand has worn by two uses" "$TAPE" '"minecraft:damage": 2'
eae_sneak_block x 109 100 3
check "the tape leaves a charger alone" "$(eae_is 109 100 3 ae2:charger)" "Test passed"
check "nothing drops" "$(eae_dropped)" "Test failed"
same "and the tape does not wear" "$(eae_held)" "$TAPE"
cmd "setblock 109 100 3 minecraft:air"; eae_bus_cell 111 100 3 "4=ae2:storage_bus"; w 20
eae_sneak_west 111 100 3
check "a storage bus part is not packed" "$(ae2say data get block 111 100 3)" 'ae2:storage_bus'
check "and nothing drops for it" "$(eae_dropped)" "Test failed"
eae_sneak_west 107 100 3; eae_stand 107.5 100 3.5; w 20
same "the interface part is packed again" "$(eae_have extendedae:package)" 1
c select extendedae:package >/dev/null; eae_stand 109.5 100 3.5; c look-at 111.05 100.5 3.5 >/dev/null; w 3
c interact 111 100 3 west --sneak >/dev/null; w 20
check "a package does not replace an occupied side" "$(ae2say data get block 111 100 3)" 'ae2:storage_bus'
same "and is kept" "$(eae_have extendedae:package)" 1

section "extendedae: slice 3d pattern modifier"
eae_hotbar_clear
eae_give 0 extendedae:pattern_modifier
cmd 'item replace entity @s hotbar.1 with ae2:processing_pattern[minecraft:custom_data={"ae2:pattern":{in:["2*minecraft:iron_ingot|0|0|"],out:["1*minecraft:gold_ingot|0|0|"]}}]'
cmd 'item replace entity @s hotbar.2 with ae2:crafting_pattern[minecraft:custom_data={"ae2:pattern":{in:["1*minecraft:oak_planks|0|0|","1*minecraft:oak_planks|0|0|"],out:["4*minecraft:stick|0|0|"],grid:"0,3"}}]'
eae_give 3 ae2:blank_pattern
eae_mod_open; shot modifier
same "the modifier opens on the multiply page" "$(eae_line_at modifier 8 6)" "Pattern Modifier (Multiply Mode)"
eae_put 1 0; eae_put 2 1
eae_click 48 28
check "x10 makes 20 iron into 10 gold" "$(eae_held)" '20\*minecraft:iron_ingot.*10\*minecraft:gold_ingot'
eae_click 78 28
check "/2 makes 10 into 5" "$(eae_held)" '10\*minecraft:iron_ingot.*5\*minecraft:gold_ingot'
eae_click 78 28
check "/2 of an odd amount is refused" "$(eae_held)" '10\*minecraft:iron_ingot.*5\*minecraft:gold_ingot'
check "the crafting pattern is left alone" "$(eae_held)" 'in: \["1\*minecraft:oak_planks|0|0|", "1\*minecraft:oak_planks|0|0|"\]'
eae_click -12 16
eae_give 4 minecraft:iron_ingot; eae_give 5 minecraft:copper_ingot
eae_put 4 33; c click-slot 4 >/dev/null; w 4; eae_put 5 34; c click-slot 5 >/dev/null; w 4
eae_click 143 28
check "replace turns iron into copper" "$(eae_held)" 'in: \["10\*minecraft:copper_ingot|0|0|"\]'
eae_give 4 minecraft:oak_planks; eae_give 5 minecraft:oak_log
eae_put 4 33; c click-slot 4 >/dev/null; w 4; eae_put 5 34; c click-slot 5 >/dev/null; w 4
eae_click 143 28
check "a replacement with no recipe leaves the crafting pattern" "$(eae_held)" 'in: \["1\*minecraft:oak_planks|0|0|", "1\*minecraft:oak_planks|0|0|"\]'
eae_click -12 16
cmd 'item replace entity @s hotbar.1 with ae2:processing_pattern[minecraft:custom_data={"ae2:pattern":{in:["3*minecraft:cobblestone|0|0|"],out:["1*minecraft:stone|0|0|"]}}]'; w 5
eae_put 1 27; eae_put 3 28
check "the clone page takes the blank pattern" "$(eae_held)" 'blankPatternInv: \[{count: 1'
eae_click 87 43
check "clone writes a copy" "$(eae_held)" 'clonePatternInv: \[{components.*3\*minecraft:cobblestone'
nocheck "and uses the blank pattern up" "$(eae_held)" 'blankPatternInv'
eae_mod_open; w 40
same "a modifier with filled slots opens again" "$(eae_title)" "Pattern Modifier"
check "with its clone still in it" "$(eae_held)" 'clonePatternInv'
eae_click 148 28
check "clear blanks both patterns" "$(eae_held)" 'patternInv: \[{count: 1, Slot: 0, id: "ae2:blank_pattern"}, {count: 1, Slot: 1, id: "ae2:blank_pattern"}\]'
c close >/dev/null; w 10
MOD_DATA=$(eae_held)
eae_stash 0 0

section "extendedae: slice 3d extended crafting terminal"
cmd "gamemode survival"; eae_hotbar_clear
cmd "setblock 100 100 2 ae2:fluix_glass_cable"; cmd "setblock 99 100 2 ae2:fluix_glass_cable"
cmd 'setblock 98 100 2 ae2:cable_bus{cable:"ae2:fluix_glass_cable"}'; w 20
eae_give 0 extendedae:ex_crafting_terminal; c select 1 >/dev/null
eae_stand 98.5 100 4.5; c look-at 98.5 100.5 2.7 >/dev/null; w 3; c interact 98 100 2 south >/dev/null; w 30
check "the terminal part is placed by hand" "$(eae_ct_part)" 'extendedae:ex_crafting_terminal'
me_online "and joins the grid" 98 100 2 3
eae_hotbar_clear; eae_ct_open
same "using it opens its screen" "$(eae_widget 55 | grep -c .)" 1
shot ex-ct
eae_give 0 minecraft:oak_planks 4
c click-slot 0 >/dev/null; w 3; eae_ct_cell 0 right; eae_ct_cell 3 right; c click-slot 0 >/dev/null; w 8
eae_ct_result
check "crafting mode makes sticks" "$(eae_inv)" 'carried=minecraft:stick\*4'
c click-slot 1 >/dev/null; w 8
eae_give 2 minecraft:stone 3; eae_ct_tab 1
check "the stonecutter tab is kept on the part" "$(eae_ct_part)" '"x:craftingMode": "1"'
eae_put 2 55; w 8; eae_ct_choice 2; eae_ct_result
check "stonecutting gives two slabs" "$(eae_inv)" 'carried=minecraft:cobblestone_slab\*2'
check "for one stone" "$(eae_inv)" '100055=minecraft:stone\*2'
c click-slot 3 >/dev/null; w 8; eae_ct_cell 0; c click-slot 2 >/dev/null; w 8
eae_give 4 minecraft:netherite_upgrade_smithing_template; eae_give 5 minecraft:diamond_sword; eae_give 6 minecraft:netherite_ingot
eae_ct_tab 2; eae_put 4 55; eae_put 5 56; eae_put 6 57; w 8; eae_ct_result
check "smithing upgrades a diamond sword" "$(eae_inv)" 'carried=minecraft:netherite_sword\*1'
c click-slot 7 >/dev/null; w 8
cmd "xp set @s 0 levels"; cmd "xp set @s 0 points"
eae_ct_tab 3; eae_put_one 1 55
c click-at "$((OX + 141))" "$((CT_TOP + 19))" >/dev/null; w 5; c type Wand >/dev/null; w 15
check "the anvil's name is kept on the part" "$(eae_ct_part)" '"x:itemName": "Wand"'
eae_ct_result
check "with no levels and no fluid the rename is refused" "$(eae_inv)" '100055=minecraft:stick\*1 carried=-'
cmd "xp set @s 3 levels"; w 10; eae_ct_result
check "with levels it is taken" "$(eae_inv)" 'carried=minecraft:stick\*1'
c click-slot 8 >/dev/null; w 8
same "for one level" "$(eae_levels)" 2
WAND=$(ae2say data get entity @s 'Inventory[{Slot:8b}]')
check "and named Wand, with no damage or other component added" "$WAND" 'components: {"minecraft:custom_name": "Wand"}'
c close >/dev/null; w 5
# No mod here ships an experience fluid, so a world data pack tags water as one.
XPPACK="$GAME_DIR/saves/$WORLD/datapacks/eae3d_xp"
mkdir -p "$XPPACK/data/c/tags/fluid"
echo '{"pack":{"description":"test: water counts as experience","min_format":1,"max_format":999,"pack_format":999}}' > "$XPPACK/pack.mcmeta"
echo '{"values":["minecraft:water"]}' > "$XPPACK/data/c/tags/fluid/experience.json"
cmd "reload"; w 100
cmd 'item replace block 102 100 0 container.1 with ae2:fluid_storage_cell_1k[custom_data={"ae2:cell":{a:[L;1000L],k:["~minecraft:water|0|0|"]}}]'; w 30
eae_ct_open; eae_put_one 1 55; w 8; eae_ct_result
check "the rename is taken with experience fluid in the network" "$(eae_inv)" 'carried=minecraft:stick\*1'
c click-slot 7 >/dev/null; w 10
same "the player's levels are untouched" "$(eae_levels)" 2
check "and the network pays 140 mB (7 points at 20 mB)" "$(ae2say data get block 102 100 0)" 'a: \[L; 860L\], k: \["~minecraft:water|0|0|"\]'
eae_put_one 1 55; c close >/dev/null; w 10
rm -rf "$XPPACK"; cmd "reload"; w 100
cmd "item replace block 102 100 0 container.1 with minecraft:air"

section "extendedae: slice 3d wireless extended terminals"
cmd "gamemode creative"; eae_hotbar_clear
cmd "setblock 100 100 3 ae2:wireless_access_point[facing=south]"; w 30
me_online "the access point is online" 100 100 3
me_insert minecraft:emerald 5
cmd "setblock 113 100 3 ae2:pattern_provider"; w 20
eae_give 0 extendedae:wireless_ex_ct; eae_give 1 extendedae:wireless_ex_pat
eae_open_at 100 100 3; eae_origin 8 84
for s in 0 1; do
  c click-slot $s >/dev/null; w 3; eae_click 201 18; w 10; eae_click 201 76; c click-slot $s >/dev/null; w 5
done
check "the access point links the crafting terminal" "$(eae_inv_data 0)" '"ae2:link": \[I; 100, 100, 3\]'
check "and the pattern access terminal" "$(eae_inv_data 1)" '"ae2:link": \[I; 100, 100, 3\]'
c close >/dev/null; w 5
cmd "gamemode survival"; c select extendedae:wireless_ex_ct >/dev/null; eae_use_air
same "an uncharged terminal says so in survival" "$(eae_bar)" "Device is low on power."
cmd "gamemode creative"; w 5; eae_use_air; w 10
same "in range the wireless extended crafting terminal opens" "$(eae_title)" "Wireless Extended Crafting Terminal"
eae_ct_geom 0
eae_click 130 10; c type emerald >/dev/null; w 15; eae_click 16 26
check "it shows network A's items" "$(eae_inv)" 'carried=minecraft:emerald\*5'
eae_click 16 26; c close >/dev/null; w 5; eae_use_air; w 10; eae_ct_geom 0
eae_give 2 ae2:energy_card 2; eae_give 3 ae2:speed_card; eae_give 4 minecraft:stone 3
c click-slot 2 >/dev/null; w 2; eae_at 9 right; eae_at 10 right
same "it takes two energy cards" "$(eae_inv | grep -o '1000\(09\|10\)=ae2:energy_card' | wc -l)" 2
eae_ct_tab 1; eae_put 4 0; w 8; eae_ct_choice 2; eae_ct_result
check "its stonecutter mode works" "$(eae_inv)" 'carried=minecraft:cobblestone_slab\*2'
c click-slot 5 >/dev/null; w 8; c close >/dev/null; w 10
WCT=$(eae_inv_data 0)
check "the mode is saved on the item" "$WCT" 'craftingMode: "1"'
check "the chosen recipe is saved on the item" "$WCT" 'stonecuttingRecipe: "minecraft:cobblestone_slab'
check "the grid is saved on the item" "$WCT" '"ae2:craft_grid": \[{count: 2, id: "minecraft:stone"}'
check "the cards are saved on the item" "$WCT" '"ae2:upgrades": \["ae2:energy_card", "ae2:energy_card"\]'
c select extendedae:wireless_ex_pat >/dev/null; eae_use_air; w 20
same "the wireless extended pattern access terminal opens" "$(eae_title)" "Wireless Extended Pattern Access Terminal"
read -r OX OY _ <<< "$(eae_pat_geom ex)"; shot ex-pat
same "it lists network A's provider" "$(eae_line_at ex-pat 34 57)" "ME Pattern Provider"
eae_give 2 ae2:energy_card 2; c click-slot 2 >/dev/null; w 2; eae_at 0 right; eae_at 1 right; c close >/dev/null; w 10
check "it takes two energy cards" "$(eae_inv_data 1)" '"ae2:upgrades": \["ae2:energy_card", "ae2:energy_card"\]'
cmd "setblock 160 99 3 minecraft:stone"; eae_stand 160.5 100 3.5; w 20
c select extendedae:wireless_ex_pat >/dev/null; eae_use_air
same "out of range the pattern access terminal refuses" "$(eae_bar)" "Wireless Out Of Range."
c select extendedae:wireless_ex_ct >/dev/null; eae_use_air
same "out of range the crafting terminal refuses" "$(eae_bar)" "Wireless Out Of Range."
c tp 104 101 8 >/dev/null; w 20
WCT=$(eae_inv_data 0)
eae_stash 0 2

section "extendedae: slice 3d oversize interface"
eae_hotbar_clear
cmd 'item replace block 102 100 0 container.2 with ae2:item_storage_cell_64k[custom_data={"ae2:cell":{a:[L;4096L],k:["minecraft:cobblestone|0|0|"]}}]'
cmd 'item replace block 102 100 0 container.3 with ae2:fluid_storage_cell_64k[custom_data={"ae2:cell":{a:[L;100000L],k:["~minecraft:water|0|0|"]}}]'
cmd "setblock 108 100 1 extendedae:oversize_interface"; w 30
me_online "the oversize interface is online" 108 100 1
# North of it: the cable row runs along its south side.
eae_oversize_open(){ c close >/dev/null; c select 9 >/dev/null; eae_from_north 108 100 1; c interact 108 100 1 >/dev/null; w 15; eae_origin 8 169; }
# DY: in the amount screen, the "+1000" (-14) or "Set" (7) button beside the window's middle.
eae_amount_button(){ local x y; read -r x y <<< "$(c ui | python3 -c 'import json, sys; w, h = json.load(sys.stdin)["gui_size"]; print(int(w // 2), int(h // 2))')"; c click-at "$((x + 51))" "$((y + $1))" >/dev/null; w 6; }
eae_oversize_open
same "its screen title" "$(eae_title)" "ME Oversize Interface"
eae_give 0 minecraft:cobblestone; eae_give 1 minecraft:water_bucket
c click-slot 0 >/dev/null; w 3; eae_click 16 61; c click-slot 0 >/dev/null; w 3
c click-slot 1 >/dev/null; w 3; eae_click 34 61 right; c click-slot 1 >/dev/null; w 10
eae_click 16 43; w 8
same "the wrench opens the amount screen" "$(eae_title)" "Select Amount"
eae_amount_button -14; eae_amount_button -14; eae_amount_button 7; w 40
check "2,001 cobblestone is held to 1,024" "$(ae2say data get block 108 100 1)" 'ghosts: "minecraft:cobblestone|0|0| 1024;'
eae_origin 8 169; eae_click 34 43; w 8; c type 00 >/dev/null; w 5; eae_amount_button 7; w 60
eventually "it stocks 1,024 cobblestone and 64,000 mB of water" 20 10 "^minecraft:cobblestone:1024 ~minecraft:water:64000$" eae_stock 108 100 1
eae_origin 8 169; w 10; shot oversize; GW=$(eae_gui_width)
check "the screen draws the stored cobblestone" "$(eae_slot_look "$EVIDENCE_STEM-oversize.png" "$GW" "$((OX + 8))" "$((OY + 71))")" ' [1-9]'
check "and the stored water" "$(eae_slot_look "$EVIDENCE_STEM-oversize.png" "$GW" "$((OX + 26))" "$((OY + 71))")" ' [1-9]'
check "while the next cell is empty" "$(eae_slot_look "$EVIDENCE_STEM-oversize.png" "$GW" "$((OX + 44))" "$((OY + 71))")" ' 0$'
eae_hotbar_clear
eae_click 16 79
check "a click on the stored cell takes a stack" "$(eae_inv)" 'carried=minecraft:cobblestone\*64'
c click-slot 0 >/dev/null; w 6; eae_click 16 79 right
check "a right click takes half" "$(eae_inv)" 'carried=minecraft:cobblestone\*32'
c click-slot 1 >/dev/null; w 6; c key shift down >/dev/null; w 3; eae_click 16 79; c key shift up >/dev/null; w 10
same "a shift click moves a stack to the inventory" "$(eae_have minecraft:cobblestone)" 160
eae_click -10 36
eae_give 8 minecraft:cobblestone 40; c click-slot 8 >/dev/null; w 3; eae_click 16 61; c click-slot 8 >/dev/null; w 3
eventually "page 2 stocks its own cell" 20 10 "minecraft:cobblestone:1024 ~minecraft:water:64000 minecraft:cobblestone:40" eae_stock 108 100 1
eae_hotbar_clear; eae_click 16 79
check "a click on page 2's stored cell takes from it" "$(eae_inv)" 'carried=minecraft:cobblestone\*40'
c click-slot 0 >/dev/null; w 6; c close >/dev/null
cmd "setblock 108 99 1 minecraft:hopper[facing=down]"
eventually "a hopper below pulls cobblestone" 20 10 'minecraft:cobblestone' ae2say data get block 108 99 1 Items
cmd "setblock 108 99 1 minecraft:stone"
eventually "and the stock is refilled" 20 10 "minecraft:cobblestone:1024 ~minecraft:water:64000 minecraft:cobblestone:40" eae_stock 108 100 1
skip "oversize interface: a middle click opening the amount screen (menu screens receive left and right clicks only; the wrench is driven instead)"

section "extendedae: slice 3e silicon block"
eae_hotbar_clear; cmd "gamemode survival"
cmd "setblock 110 100 16 extendedae:silicon_block"; w 10
check "the block is in #c:storage_blocks/silicon" "$(eae_is 110 100 16 '#c:storage_blocks/silicon')" "Test passed"
eae_stand 110.5 100 18.5; c look-at block 110 100 16 >/dev/null; w 3
eae_give 0 minecraft:diamond_pickaxe; c select 1 >/dev/null
same "mined with a pickaxe it drops itself" "$(eae_break 110 100 16)" "extendedae:silicon_block*1"
eae_give 2 extendedae:silicon_block
check "the item is in #c:storage_blocks/silicon" "$(ae2say 'execute if items entity @s container.* #c:storage_blocks/silicon')" "Test passed"
# At the cable row's east end: the cutter connects on its sides, not its front or back.
cmd "setblock 115 100 2 extendedae:circuit_cutter"; w 20
cmd 'data merge block 115 100 2 {fluids:[{Fluid:"minecraft:water",Amount:1000}]}'
cmd "item replace block 115 100 2 container.0 with extendedae:silicon_block"
eventually "the circuit cutter makes 9 printed silicon of it" 40 10 'count: 9, Slot: 1b, id: "ae2:printed_silicon"' ae2say data get block 115 100 2
check "for 100 mB of water" "$(ae2say data get block 115 100 2)" 'Amount: 900'

section "extendedae: slice 3e fishbig"
cmd "gamemode creative"; eae_hotbar_clear; eae_give 0 extendedae:fishbig; c select 1 >/dev/null
# X FACING PX PZ: places fishbig at X 100 16 from the viewer at PX PZ.
eae_fish(){
  eae_stand "$3" 100 "$4"; c look-at "$1.5" 100.0 16.5 >/dev/null; w 5; c interact "$1" 99 16 up >/dev/null; w 10
  check "fishbig placed from the $2 faces $2" "$(eae_is "$1" 100 16 "extendedae:fishbig[facing=$2]")" "Test passed"
}
eae_fish 112 south 112.5 18.5
eae_fish 114 north 114.5 14.5
eae_fish 116 west 114.5 16.5
cmd "setblock 119 100 16 minecraft:water"; w 5
eae_fish 119 east 121.5 16.5
check "placed in water it is waterlogged" "$(eae_is 119 100 16 'extendedae:fishbig[waterlogged=true]')" "Test passed"
check "placed in air it is not" "$(eae_is 112 100 16 'extendedae:fishbig[waterlogged=false]')" "Test passed"
cmd "setblock 118 100 16 minecraft:air"; cmd "setblock 120 100 16 minecraft:air"
eae_hotbar_clear; eae_open_at 112 100 16
check "it has no screen" "$(c screen)" '"screen": *"playing"'

section "extendedae: slice 3d/3e state persists across kit_relaunch"
c close >/dev/null; c tp 104 101 8 >/dev/null; w 40
CT_PART=$(eae_ct_part); STOCK=$(eae_stock 108 100 1)
kit_relaunch
c tp 104 101 8 >/dev/null; w 100
eventually "after the restart the connector pair is still connected" 20 10 "Test passed" eae_is 101 100 3 'extendedae:wireless_connect[connected=true]'
eventually "and still one grid" 20 10 "^$(eae_grid 101 100 2)\$" eae_grid 137 100 2
cmd "gamemode creative"; eae_open_at 101 100 3; eae_origin 8 169; shot connector-restart
same "its status is Working" "$(eae_line_at connector-restart 8 20)" "Status: Working"
c close >/dev/null
same "the hub keeps its eight links" "$(ae2say data get block 100 100 1 | grep -o 'freq[0-7]: -\?[0-9]*L' | sort | tr '\n' ' ')" "$HUB_LINKS"
same "the advanced tool keeps its queue" "$(eae_inv_data 10)" "$TOOL_DATA"
same "the pattern modifier keeps its inventories" "$(eae_inv_data 9)" "$MOD_DATA"
same "the wireless terminal keeps its settings" "$(eae_inv_data 11)" "$WCT"
check "the extended terminal part was in anvil mode" "$CT_PART" '"x:craftingMode": "3"'
same "and keeps its mode and name" "$(eae_ct_part)" "$CT_PART"
eae_hotbar_clear; eae_ct_open
check "and its grid" "$(eae_inv)" '100055=minecraft:stick\*1'
c close >/dev/null
same "the oversize interface keeps its stock" "$(eae_stock 108 100 1)" "$STOCK"
cmd "gamemode survival"; eae_hotbar_clear; eae_give 0 minecraft:diamond_pickaxe; c select 1 >/dev/null
cmd "kill @e[type=item]"; eae_from_north 108 100 1
same "breaking it drops the stock as items, with itself" "$(eae_break 108 100 1)" "extendedae:oversize_interface*1 minecraft:cobblestone*1064"
cmd "kill @e[type=item]"; cmd "gamemode creative"; eae_hotbar_clear; c tp 104 101 8 >/dev/null; w 10

section "extendedae: slice 3d/3e recipes"
skip "slices 3d/3e: crafting-table recipes are not driven (sunrise-ctl has no recipe-craft command)"

section "extendedae: slices 3a to 3c"
skip "slices 3a to 3c: one check each as PARITY.md lists them is not part of this suite yet"

# ---- Parity sweep (eae-parity-sweep): the rows PARITY.md still listed untested, on a pad of their own at x 150..200.
section "extendedae: sweep fixture: a crafting table"
cmd "gamemode creative"
pad 150 -4 200 40 100
c tp 156 101 12 >/dev/null; w 20
cmd "setblock 152 100 0 minecraft:crafting_table"
# PATTERN ITEM...: crafts in the table at 152 100 0. PATTERN is 9 cells of the letters A, B, ... (the items in order) or "." for an empty cell; prints the result as "item xN", or "nothing".
eae_craft_n(){
  local pat=$1 items i s ch idx; shift; items=("$@")
  c close >/dev/null; cmd "clear @s"
  w 3; face 152 100 0; c interact 152 100 0 >/dev/null; w 8
  for s in 0 1 2 3 4 5 6 7 8; do
    ch=${pat:$s:1}; [ "$ch" = . ] && continue
    idx=$(( $(printf '%d' "'$ch") - 65 ))
    cmd "item replace entity @s hotbar.0 with ${items[$idx]} 1"; w 2
    c click-slot 0 >/dev/null; c click-slot $((100 + s)) >/dev/null
  done
  w 5
  c menu | python3 -c 'import json, sys; print(next(("%s x%d" % (s["stack"]["item"], s["stack"]["count"]) for s in json.load(sys.stdin)["slots"] if s["slot"] == 200 and s["stack"]), "nothing"))'
  c close >/dev/null; w 3
}
# PATTERN ITEM...: the same craft, but the result is taken into hotbar slot 2 and printed as "components | hover name", the name being the one the game's item-replace chat line shows for a stack with those components.
eae_craft_made(){
  local pat=$1 items i s ch idx; shift; items=("$@")
  c close >/dev/null; cmd "clear @s"
  w 3; face 152 100 0; c interact 152 100 0 >/dev/null; w 8
  for s in 0 1 2 3 4 5 6 7 8; do
    ch=${pat:$s:1}; [ "$ch" = . ] && continue
    idx=$(( $(printf '%d' "'$ch") - 65 ))
    cmd "item replace entity @s hotbar.0 with ${items[$idx]} 1"; w 2
    c click-slot 0 >/dev/null; c click-slot $((100 + s)) >/dev/null
  done
  w 5
  c click-slot 200 >/dev/null; c click-slot 2 >/dev/null; w 3
  c close >/dev/null; w 3
  local comps; comps=$(c inventory | python3 -c 'import json, sys; print(json.load(sys.stdin)["hotbar"][2].get("components", "none"))')
  echo "$comps | $(ae2say "item replace entity @s inventory.5 with extendedae:infinity_cell[custom_data=$(echo "$comps" | sed 's/^{"minecraft:custom_data"://; s/}$//')]" | grep -o '\[[^]]*\]')"
}

section "extendedae: sweep recipes: infinity cells, upgrade items, extended blocks and buses (real crafting table)"
GLASS=ae2:quartz_glass; WATER=minecraft:water_bucket; LAVA=minecraft:lava_bucket; CELL16=ae2:cell_component_16k; DIAMOND=minecraft:diamond
same "water_cell makes an infinity cell with the water record, named after it" "$(eae_craft_made ABABCBDDD $GLASS $WATER $CELL16 $DIAMOND)" '{"minecraft:custom_data":{record:"~minecraft:water|0|0|"}} | [ME Infinity Water Cell]'
same "cobblestone_cell makes an infinity cell with the cobblestone record, named after it" "$(eae_craft_made ABACDCEEE $GLASS $LAVA $WATER $CELL16 $DIAMOND)" '{"minecraft:custom_data":{record:"minecraft:cobblestone|0|0|"}} | [ME Infinity Cobblestone Cell]'
same "a water cell needs the 16k component: a 4k one makes nothing" "$(eae_craft_n ABABCBDDD $GLASS $WATER ae2:cell_component_4k $DIAMOND)" "nothing"
same "epa makes the extended pattern access terminal part" "$(eae_craft_n .A.BCB.B. minecraft:redstone_lamp ae2:logic_processor ae2:pattern_access_terminal)" "extendedae:ex_pattern_access_part x1"
same "epa_upgrade makes the pattern terminal upgrade" "$(eae_craft_n .A.BBB... minecraft:redstone_lamp ae2:logic_processor)" "extendedae:pattern_terminal_upgrade x1"
same "epp_upgrade (shapeless) makes the pattern provider upgrade" "$(eae_craft_n .A...B..C ae2:capacity_card ae2:capacity_card ae2:engineering_processor)" "extendedae:pattern_provider_upgrade x1"
same "ei_upgrade (shapeless) makes the interface upgrade" "$(eae_craft_n .A...B..C ae2:capacity_card ae2:capacity_card ae2:logic_processor)" "extendedae:interface_upgrade x1"
same "ebus_upgrade (shapeless) makes the io bus upgrade" "$(eae_craft_n .A...B..C ae2:speed_card ae2:speed_card ae2:calculation_processor)" "extendedae:io_bus_upgrade x1"
same "epp: a pattern provider, 2 capacity cards and an engineering processor make the extended pattern provider" "$(eae_craft_n AB.BC.... ae2:pattern_provider ae2:capacity_card ae2:engineering_processor)" "extendedae:ex_pattern_provider x1"
same "ei: an interface, 2 capacity cards and a logic processor make the extended interface" "$(eae_craft_n AB.BC.... ae2:interface ae2:capacity_card ae2:logic_processor)" "extendedae:ex_interface x1"
same "ei with a calculation processor instead makes nothing" "$(eae_craft_n AB.BC.... ae2:interface ae2:capacity_card ae2:calculation_processor)" "nothing"
same "ebus_in: an import bus, 2 speed cards and a calculation processor make the extended import bus" "$(eae_craft_n AB.BC.... ae2:import_bus ae2:speed_card ae2:calculation_processor)" "extendedae:ex_import_bus_part x1"
same "ebus_out: an export bus, 2 speed cards and a calculation processor make the extended export bus" "$(eae_craft_n AB.BC.... ae2:export_bus ae2:speed_card ae2:calculation_processor)" "extendedae:ex_export_bus_part x1"
cmd "clear @s"

section "extendedae: sweep fixture: a network with an extended provider"
c close >/dev/null; cmd "gamemode creative"
me_network 160 100 0
cmd "setblock $ME_PORT extendedae:ex_pattern_provider"
w 30
me_online "the sweep network's controller is online" $ME_CONTROLLER
me_online "the sweep extended provider is online" $ME_PORT
# The sweep provider's screen origin: sets PX PY from where slot 0 was drawn (slot 0 is at 8, 42).
eae_prov_open(){ c close >/dev/null; w 3; face 161 100 3 3; c interact 161 100 3 >/dev/null; w 10; local x y; read -r x y _ <<< "$(eae_widget 0)"; PX=$((x - 8)); PY=$((y - 42)); }
# DX DY: clicks the open provider screen at that offset from its origin.
eae_prov_click(){ c click-at "$((PX + $1))" "$((PY + $2))" >/dev/null; w 6; }
P_DATA(){ ae2say data get block $ME_PORT "$1"; }
eae_prov_open
check "the provider screen opens" "$(eae_title)" "Extended Pattern Provider"
section "extendedae: sweep provider: the blocking, lock and show buttons and the priority tab write the provider's state"
eae_prov_click -10 15
check "the blocking button turns blocking mode on" "$(P_DATA blocking)" 'data: 1L'
eae_prov_click -10 15
check "and a second click turns it off" "$(P_DATA blocking)" 'data: 0L'
for want in 1 2 3 4 0; do eae_prov_click -10 35; check "the lock button steps lock mode to $want" "$(P_DATA lock)" "data: ${want}L"; done
eae_prov_click -10 55
check "the show button hides the provider from the access terminal" "$(P_DATA pat_hide)" 'data: 1L'
eae_prov_click -10 55
check "and a second click shows it again" "$(P_DATA pat_hide)" 'data: 0L'
eae_prov_click 165 11
same "the priority tab opens the priority screen" "$(eae_title)" "Priority"
c type 42 >/dev/null; w 6
check "typing 42 sets the provider's priority" "$(P_DATA priority)" 'data: 42L'
c key enter tap >/dev/null; w 10
same "Enter returns to the provider screen" "$(eae_title)" "ME Extended Pattern Provider"
c close >/dev/null; w 3

section "extendedae: sweep creative tab Extended AE2"
c close >/dev/null; cmd "gamemode creative"; c open-inventory >/dev/null; w 8
c click-at 354 42 >/dev/null; w 5; c click-at 236 71 >/dev/null; w 5
shot sweep-creative-tab
same "the creative inventory's third tab on page 2 is titled Extended AE2" "$(eae_text "$EVIDENCE_STEM-sweep-creative-tab.png" "$(eae_gui_width)" 177 88 404040)" "Extended AE2"
TAB_ITEMS=$(c ui | python3 -c 'import json, sys; print(" ".join(w["stack"]["item"] for w in json.load(sys.stdin)["widgets"] if w["kind"] == "slot" and w.get("stack") and w["id"].startswith("slot-9")))')
check "the tab lists the extended pattern provider" "$TAB_ITEMS" "extendedae:ex_pattern_provider"
check "the tab lists the extended interface" "$TAB_ITEMS" "extendedae:ex_interface"
check "the tab lists the infinity cell" "$TAB_ITEMS" "extendedae:infinity_cell"
check "the tab lists the extended drive" "$TAB_ITEMS" "extendedae:ex_drive"
c close >/dev/null; w 3

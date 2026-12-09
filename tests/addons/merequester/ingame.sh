#!/bin/bash
# ME Requester in-game test suite; runs via tests/ingame.sh against a local singleplayer game only.
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  exec "$(cd "$(dirname "$0")/../../.." && pwd)/tests/ingame.sh" "$0"
fi

blk(){ say "data get block $*" | python3 -c 'import json, sys; print("\n".join(json.load(sys.stdin).get("chat", [])))'; }
screen_title(){ c screen | python3 -c 'import json, sys; print(" ".join(t["text"] for t in json.load(sys.stdin).get("title", [])))'; }
screen_kind(){ c state | python3 -c 'import json, sys; print(json.load(sys.stdin)["screen"])'; }
# X Y Z N: the saved NBT of request slot N of the requester there.
req_slot(){ blk "$1" "$2" "$3" | python3 -c '
import re, sys
slots = re.findall(r"\{[^{}]*state: [01]b[^{}]*\}", sys.stdin.read())
n = int(sys.argv[1])
print(slots[n] if n < len(slots) else "no slot %d" % n)' "$4"; }
# X Y Z SIDE=part ...: a cable bus holding a fluix glass cable and those parts (sides 0 down .. 4 west, 5 east).
bus_cell(){
  local at="$1 $2 $3" nbt='cable:"ae2:fluix_glass_cable"' p; shift 3
  for p in "$@"; do nbt="$nbt,p${p%%=*}:{id:\"${p#*=}\"}"; done
  cmd "setblock $at minecraft:air"; cmd "setblock $at ae2:cable_bus{$nbt}"
}
# DX DY: the screen point of an offset inside the 195x231 terminal GUI.
term_xy(){
  c ui | python3 -c '
import json, sys
dx, dy = float(sys.argv[1]), float(sys.argv[2])
sw, sh = json.load(sys.stdin)["gui_size"]
print(int((sw - 195.0) / 2.0 + dx), int((sh - 231.0) / 2.0 + dy))' "$1" "$2"
}
# DX DY [right]
term_click(){
  local x y
  read -r x y <<< "$(term_xy "$1" "$2")"
  c click-at "$x" "$y" ${3:+"$3"} >/dev/null; w 3
}
row_y(){ echo $((19 + 19 * $1 + 9)); }
term_toggle(){ term_click 16 "$(row_y "$1")"; }
term_search_clear(){ term_click 136 10 right; }
term_search(){ c type "$1" >/dev/null; w 5; }
term_scroll_top(){ term_click 181 19; }
term_scroll_bottom(){ term_click 181 131; }
# The title area: leaves no tooltip over a list row.
term_unhover(){ term_click 60 8; }
# ROW ITEM AMOUNT BATCH
term_set_row(){
  local y; y=$(row_y "$1")
  cmd "item replace entity @s hotbar.7 with $2 1"; w 3
  c click-slot 7 >/dev/null; w 2
  term_click 33 "$y"
  c click-slot 7 >/dev/null; w 2
  cmd "item replace entity @s hotbar.7 with minecraft:air"; w 2
  term_click 67 "$y" right
  c type "$3" >/dev/null; w 2
  term_click 110 "$y" right
  c type "$4" >/dev/null; w 2
  term_click 138 "$y"; w 5
}
# PNG ROW: screenshots into PNG and names the colour of that row's status icon.
status_icon(){
  local x y gw
  read -r x y <<< "$(term_xy 155 "$(row_y "$2")")"
  gw=$(c ui | python3 -c 'import json, sys; print(json.load(sys.stdin)["gui_size"][0])')
  c screenshot "$1" >/dev/null
  python3 -c '
import sys
from PIL import Image
path, x, y, gui_w = sys.argv[1], float(sys.argv[2]), float(sys.argv[3]), float(sys.argv[4])
img = Image.open(path).convert("RGB")
scale = img.width / gui_w
rgb = img.getpixel((int((x + 0.5) * scale), int((y + 0.5) * scale)))
names = {(76, 175, 80): "green", (229, 57, 53): "red", (30, 136, 229): "blue", (255, 179, 0): "amber"}
print(names.get(rgb, "rgb%s" % (rgb,)))' "$1" "$x" "$y" "$gw"
}
# X Y Z FROMX: stand at FROMX and use that block with an empty hand.
use_empty_handed(){
  c close >/dev/null 2>&1; w 3
  cmd "item replace entity @s hotbar.0 with minecraft:air"; w 3; c select 1 >/dev/null
  c tp "$4" "$2" "$3.5" >/dev/null; w 3; c look-at block "$1" "$2" "$3" >/dev/null; w 3
  c interact "$1" "$2" "$3" >/dev/null; w 10
}
term_open(){ use_empty_handed 47 100 2 49.5; }

# DX DY: the screen point of an offset inside the 195x212 requester GUI.
req_xy(){
  c ui | python3 -c '
import json, sys
dx, dy = float(sys.argv[1]), float(sys.argv[2])
sw, sh = json.load(sys.stdin)["gui_size"]
print(int((sw - 195.0) / 2.0 + dx), int((sh - 212.0) / 2.0 + dy))' "$1" "$2"
}
req_click(){ local x y; read -r x y <<< "$(req_xy "$1" "$2")"; c click-at "$x" "$y" ${3:+"$3"} >/dev/null; w 3; }
rrow_y(){ echo $((19 + 19 * $1 + 9)); }
# FILE GUIW X0 Y0 COLORHEX: the text of the glyphs (ascii font) drawn at that GUI point in that colour.
mr_text(){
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

req_open(){ use_empty_handed "$1" "$2" "$3" "$(($1 + 2)).5"; }
# PNG ROW: the colour name of that row's status icon on the open requester screen.
rstatus_icon(){
  local x y gw
  read -r x y <<< "$(req_xy 155 "$(rrow_y "$2")")"
  gw=$(c ui | python3 -c 'import json, sys; print(json.load(sys.stdin)["gui_size"][0])')
  c screenshot "$1" >/dev/null
  python3 -c '
import sys
from PIL import Image
path, x, y, gui_w = sys.argv[1], float(sys.argv[2]), float(sys.argv[3]), float(sys.argv[4])
img = Image.open(path).convert("RGB")
scale = img.width / gui_w
rgb = img.getpixel((int((x + 0.5) * scale), int((y + 0.5) * scale)))
names = {(76, 175, 80): "green", (229, 57, 53): "red", (30, 136, 229): "blue", (255, 179, 0): "amber"}
print(names.get(rgb, "rgb%s" % (rgb,)))' "$1" "$x" "$y" "$gw"
}
# DX DY NAME: hovers the open requester screen at that offset and prints the tooltip's first line from a screenshot.
req_tip(){
  local mx my gw out x0 y0
  req_click "$1" "$2"
  read -r mx my <<< "$(req_xy "$1" "$2")"
  gw=$(c ui | python3 -c 'import json, sys; print(json.load(sys.stdin)["gui_size"][0])')
  c screenshot "$EVIDENCE_STEM-$3.png" >/dev/null
  for x0 in $((mx + 12)) 4; do for y0 in $((my - 12)) $((my - 13)) $((my - 11)); do
    out=$(mr_text "$EVIDENCE_STEM-$3.png" "$gw" "$x0" "$y0" ffffff)
    case "$out" in ""|*\?*) ;; *) echo "$out"; return 0;; esac
  done; done
  echo "unreadable"
}
gametime(){ say "time query gametime" | python3 -c 'import json, sys; print(json.load(sys.stdin).get("result", ""))'; }
stored(){ blk "$@" | python3 -c 'import re, sys; m = re.search(r"internalCurrentPower: ([0-9.E]+)d", sys.stdin.read()); print(float(m.group(1)) if m else 0.0)'; }
tstep(){
  local to=$(($(gametime) + $1)) _
  cmd "tick step $1"
  for _ in $(seq 1 60); do [ "$(gametime)" -ge "$to" ] && { w 2; return 0; }; w 5; done
  no "tick step $1 finished" "gametime $(gametime), want $to"; return 1
}
within(){ python3 -c 'import sys; v, a, b = map(float, sys.argv[1:]); print("yes" if a <= v <= b else "no: %s" % v)' "$1" "$2" "$3"; }
vec(){ case $1 in north) echo "0 0 -1";; south) echo "0 0 1";; west) echo "-1 0 0";; east) echo "1 0 0";; up) echo "0 1 0";; down) echo "0 -1 0";; esac; }
# FACING DIR X Z: a requester at X 104 Z facing FACING, a cable on its DIR side and a creative energy cell behind the cable.
side_case(){
  local f=$1 d=$2 x=$3 z=$4 dx dy dz
  read -r dx dy dz <<< "$(vec "$d")"
  cmd "setblock $x 104 $z merequester:requester[facing=$f]"
  cmd "setblock $((x + dx)) $((104 + dy)) $((z + dz)) ae2:fluix_glass_cable"
  cmd "setblock $((x + 2 * dx)) $((104 + 2 * dy)) $((z + 2 * dz)) ae2:creative_energy_cell"
}
# CX FACE PX PY PZ AX AY AZ: the player at P looks at the block at A and uses its FACE with a requester in hand; prints the placed block's state.
place_from(){
  hand merequester:requester
  stand_at "$3" "$4" "$5"; c look-at block "$6" "$7" "$8" >/dev/null; w 3
  c interact "$6" "$7" "$8" "$2" >/dev/null; w 10
}
# X Y Z: the player teleported there, retried until the game reports its block.
stand_at(){
  local i want
  want=$(python3 -c 'import math, sys; print([math.floor(float(sys.argv[1])), math.floor(float(sys.argv[3]))])' "$@")
  for i in 1 2 3 4 5; do
    c release >/dev/null; cmd "tp @s $1 $2 $3"; w 6
    [ "$(c state | python3 -c 'import json, sys; p = json.load(sys.stdin)["player"]["block_pos"]; print([p[0], p[2]])')" = "$want" ] && return 0
  done
  return 1
}
# X Y Z: opens the crafting table there, retried until a screen shows.
table_open(){
  local i
  for i in 1 2 3 4; do
    c close >/dev/null 2>&1; w 3; stand_at "$1.5" "$2" "$(($3 + 2)).5"; c look-at block "$1" "$2" "$3" >/dev/null; w 3
    c interact "$1" "$2" "$3" >/dev/null; w 10
    [ "$(screen_kind)" != playing ] && return 0
  done
  return 1
}
# The item entities near the player as sorted "item*count" words.
tally(){
  c entities 8 item | python3 -c '
import collections, json, sys
t = collections.Counter()
for e in json.load(sys.stdin)["entities"]: t[e["item"]["item"]] += e["item"]["count"]
print(" ".join("%s*%d" % kv for kv in sorted(t.items())))'
}
# ITEM*N ...: fills the open crafting table's 3x3 grid in row-major order ("-" is an empty cell).
table_fill(){
  local i=0 e
  for e in "$@"; do
    if [ "$e" != "-" ]; then
      cmd "item replace entity @s hotbar.7 with $e 1"; w 2
      c click-slot 7 >/dev/null; w 2; c click-slot "$((100 + i))" >/dev/null; w 2
    fi
    i=$((i + 1))
  done
}

section "merequester: ME network fixture"
pad 20 -4 36 12 100
c tp 28 101 8 >/dev/null; w 20
me_network 24 100 0
# shellcheck disable=SC2086
me_online "merequester fixture controller is online" $ME_CONTROLLER
# shellcheck disable=SC2086
me_online "merequester fixture drive is online" $ME_DRIVE

section "merequester: slice 1 (requester block)"
skip "slice 1: merequester:requester joins the ME network at ME_PORT"
skip "slice 1: requester dispatches autocrafting to maintain threshold and batch"
skip "slice 1: requester config and state persist across kit_relaunch"

section "merequester: slice 2 (1) fixture"
pad 40 -4 56 12 100
c tp 48 101 8 >/dev/null; w 20
cmd "gamemode creative"
me_network 44 100 0
cmd "setblock 44 100 1 ae2:4k_crafting_storage"
cmd "setblock 46 100 1 ae2:pattern_provider"
cmd "setblock 47 100 1 ae2:molecular_assembler"
w 20
cmd 'item replace block 46 100 1 container.0 with ae2:crafting_pattern[minecraft:custom_data={"ae2:pattern":{in:["1*minecraft:oak_log|0|0|"],out:["4*minecraft:oak_planks|0|0|"]}}] 1'
# A birch pattern with no birch logs stored: without a pattern the request stays IDLE, never MISSING.
cmd 'item replace block 46 100 1 container.1 with ae2:crafting_pattern[minecraft:custom_data={"ae2:pattern":{in:["1*minecraft:birch_log|0|0|"],out:["4*minecraft:birch_planks|0|0|"]}}] 1'
w 10
me_online "slice 2 crafting CPU is online" 44 100 1
me_online "slice 2 pattern provider is online" 46 100 1
me_insert minecraft:oak_log 8
same "slice 2: 8 oak logs are in ME storage" "$(me_count minecraft:oak_log)" "8"

section "merequester: slice 2 (2) two requesters, one named Beta Stock"
cmd "setblock 45 100 3 merequester:requester[facing=south]"
cmd "setblock 46 100 2 ae2:fluix_glass_cable"
cmd 'setblock 46 100 3 merequester:requester[facing=south]{components:{"minecraft:custom_name":"Beta Stock"}}'
w 20
me_online "default-named requester is online" 45 100 3
me_online "Beta Stock requester is online" 46 100 3
check "the second requester's block data holds the name" "$(blk 46 100 3)" "Beta Stock"

section "merequester: slice 2 (3) flat terminal placed beside a cable"
check "the terminal item is named ME Requester Terminal" "$(say 'give @s merequester:requester_terminal 1')" "ME Requester Terminal"
cmd "clear @s merequester:requester_terminal"
hand merequester:requester_terminal
c tp 49.5 100 2.5 >/dev/null; w 3; c look-at block 46 100 2 >/dev/null; w 3
c interact 46 100 2 >/dev/null; w 10
check "the requester terminal was placed on the cable" "$(c block 47 100 2)" "merequester:requester_terminal"
me_online "flat terminal is online" 47 100 2
check "flat terminal uses 1 channel" "$(me_node 47 100 2)" "channels=1"
cmd "item replace entity @s hotbar.0 with minecraft:air"; w 10
shot terminal-placed

section "merequester: slice 2 (4) the terminal opens and lists requesters by name"
term_open
same "the requester terminal screen opens" "$(screen_title)" "ME Requ. Terminal"
term_unhover
shot terminal-two-requesters
term_scroll_bottom; term_unhover
shot terminal-default-group
term_scroll_top
term_toggle 1
eventually "row 1 is Beta Stock's first slot (toggled off)" 5 5 "state: 0b" req_slot 46 100 3 0
nocheck "the default-named requester was not touched" "$(blk 45 100 3)" "state: 0b"
term_toggle 1
eventually "Beta Stock's first slot toggled back on" 5 5 "state: 1b" req_slot 46 100 3 0

section "merequester: slice 2 (5) name search, remote edit drives autocrafting"
term_open
term_search "me req"
term_set_row 1 minecraft:oak_planks 8 4
check "remote ghost key reached the default-named requester" "$(req_slot 45 100 3 0)" "minecraft:oak_planks|0|0|"
check "remote amount reached it" "$(req_slot 45 100 3 0)" "amount: 8L"
check "remote batch reached it" "$(req_slot 45 100 3 0)" "batch: 4L"
nocheck "Beta Stock was hidden by the search and not edited" "$(blk 46 100 3)" "oak_planks"
term_unhover
shot terminal-search-edit
c close >/dev/null; w 3
eventually "autocrafting reaches at least 8 oak planks" 15 20 "^[89]$\|^[1-9][0-9]$" me_count minecraft:oak_planks
eventually "default-named requester returns to active=false" 20 10 "active=false" c block 45 100 3

section "merequester: slice 2 (6) right-click clears the search, name search, MISSING status"
term_open
term_search "me req"
term_search_clear
term_search "beta"
term_unhover
same "the slot's status icon is green before the edit" "$(status_icon "$GAME_DIR.status.png" 1)" "green"
term_set_row 1 minecraft:birch_planks 4 1
check "remote ghost key reached Beta Stock" "$(req_slot 46 100 3 0)" "minecraft:birch_planks|0|0|"
check "remote amount and batch reached Beta Stock" "$(req_slot 46 100 3 0)" "amount: 4L.*batch: 1L\|batch: 1L.*amount: 4L"
nocheck "the default-named requester did not get the birch edit" "$(blk 45 100 3)" "birch_planks"
eventually "Beta Stock goes active=true with birch logs absent" 20 10 "active=true" c block 46 100 3
term_unhover
eventually "the open terminal shows the MISSING icon (red)" 30 3 "^red$" status_icon "$EVIDENCE_STEM-terminal-missing-status.png" 1
echo "  screenshot $(basename "$EVIDENCE_STEM-terminal-missing-status.png")"

section "merequester: slice 2 (7) item name search, toggle, Enter submit, no match"
term_search_clear
term_search "oak"
term_toggle 1
eventually "toggle in the terminal disables the oak slot" 5 5 "state: 0b" req_slot 45 100 3 0
term_toggle 1
eventually "a second toggle enables it again" 5 5 "state: 1b" req_slot 45 100 3 0
term_click 67 "$(row_y 1)" right
c type 12 >/dev/null; w 2
c key enter tap >/dev/null; w 5
eventually "Enter submits the focused amount field" 5 5 "amount: 12L" req_slot 45 100 3 0
term_search_clear
term_search "zzz"
term_unhover
shot terminal-no-match

section "merequester: slice 2 (8) offline"
term_search_clear
same "the terminal is open before the cable is cut" "$(screen_title)" "ME Requ. Terminal"
# The drive and pattern provider bridge 45 100 1, so only the terminal's own cable disconnects it.
cmd "setblock 46 100 2 minecraft:air"
me_offline "flat terminal goes offline" 47 100 2
w 20
same "the screen stays open while offline" "$(screen_title)" "ME Requ. Terminal"
term_unhover
shot terminal-offline
cmd "setblock 46 100 2 ae2:fluix_glass_cable"
me_online "flat terminal is back online" 47 100 2
w 40
shot terminal-back-online

section "merequester: slice 2 (9) out of reach closes the screen"
term_open
same "the terminal is open before leaving reach" "$(screen_title)" "ME Requ. Terminal"
c tp 70 101 8 >/dev/null
eventually "the screen closes out of reach" 10 5 "^playing$" screen_kind
c tp 48 101 8 >/dev/null; w 10

section "merequester: slice 2 (10) cable bus form"
c close >/dev/null 2>&1
bus_cell 45 100 2 4=merequester:requester_terminal
w 20
me_online "hosted terminal online" 45 100 2 4
check "hosted terminal uses 1 channel" "$(me_node 45 100 2 4)" "channels=1"
use_empty_handed 45 100 2 43.5
same "the hosted terminal's screen opens" "$(screen_title)" "ME Requ. Terminal"
term_unhover
shot terminal-on-cable-bus
c close >/dev/null; w 3
bus_cell 45 100 2
w 20
nocheck "the empty cable bus has no west node" "$(me_node 45 100 2 4)" "online=true"
hand merequester:requester_terminal
c tp 43.5 100 2.5 >/dev/null; w 3; c look-at block 45 100 2 >/dev/null; w 3
c interact 45 100 2 >/dev/null; w 10
me_online "the item used on a cable bus side places an online part there" 45 100 2 4
cmd "item replace entity @s hotbar.0 with minecraft:air"; w 10
shot terminal-bus-placed
cmd "setblock 45 100 2 ae2:fluix_glass_cable"
me_online "flat terminal is online after restoring the cable" 47 100 2

section "merequester: slice 2 order by position within a name, item-placed name"
hand 'merequester:requester[minecraft:custom_name="Beta Stock"]'
c tp 44.5 100 5.5 >/dev/null; w 3
c place 44 100 3 >/dev/null; w 20
check "a named requester item was placed" "$(c block 44 100 3)" "merequester:requester"
me_online "the item-placed requester is online" 44 100 3
check "its block data holds the item's name" "$(blk 44 100 3)" "Beta Stock"
term_open
term_search "beta"
term_scroll_bottom; term_unhover
shot terminal-name-order
term_toggle 1
eventually "under one name the lower position lists first (row 1 is now 46 100 3)" 5 5 "state: 0b" req_slot 46 100 3 0
nocheck "the lower-position requester was not toggled" "$(blk 44 100 3)" "state: 0b"
term_toggle 1
eventually "46 100 3 slot 0 toggled back on" 5 5 "state: 1b" req_slot 46 100 3 0

section "merequester: slice 2 (11) removing the terminal closes the screen"
term_open
same "the terminal is open before removal" "$(screen_title)" "ME Requ. Terminal"
cmd "setblock 47 100 2 minecraft:air"
eventually "the screen closes when the terminal is removed" 10 5 "^playing$" screen_kind
me_offline "the removed terminal has no node" 47 100 2

section "merequester: sweep (1) idle power of the requester and the terminal"
cmd "gamemode creative"
pad 28 14 62 34 100
c tp 44 101 26 >/dev/null; w 10
for x in 30 36 42 48; do
  cmd "setblock $x 100 20 ae2:dense_energy_cell{internalCurrentPower:1000000.0d}"
  cmd "setblock $x 100 21 ae2:fluix_glass_cable"
done
cmd "setblock 36 100 22 merequester:requester[facing=south]"
bus_cell 42 100 21 3=merequester:requester_terminal
hand merequester:requester_terminal
c tp 48.5 100 25.5 >/dev/null; w 3; c look-at block 48 100 21 >/dev/null; w 3
c interact 48 100 21 >/dev/null; w 10
cmd "item replace entity @s hotbar.0 with minecraft:air"; w 40
me_online "the powered-grid requester is online" 36 100 22
me_online "the terminal part on a cable bus is online" 42 100 21 3
me_online "the flat terminal beside a cable is online" 48 100 22
cmd "tick freeze"; w 3
for x in 30 36 42 48; do echo "$x $(stored $x 100 20)"; done > "$GAME_DIR.p0"
tstep 100
for x in 30 36 42 48; do echo "$x $(stored $x 100 20)"; done > "$GAME_DIR.p1"
cmd "tick unfreeze"; w 3
read -r A B C D <<< "$(paste "$GAME_DIR.p0" "$GAME_DIR.p1" | python3 -c '
import sys
print(*[(float(l.split()[1]) - float(l.split()[3])) / 100 for l in sys.stdin])')"
echo "  AE/t drawn per grid: control $A, requester $B, hosted terminal $C, flat terminal $D"
same "a grid with a cable only draws nothing" "$(within "$A" -0.001 0.001)" yes
same "the requester grid draws 5.0 AE/t more (plus its channel's 1/128 per cable)" "$(within "$B" 4.98 5.06)" yes
same "the hosted terminal draws 0.5 AE/t" "$(within "$C" 0.48 0.56)" yes
same "the flat terminal draws 0.5 AE/t" "$(within "$D" 0.48 0.56)" yes

section "merequester: sweep (2) five exposed sides, the front face never connects"
c tp 44 101 24 >/dev/null; w 10
conn(){ me_node "$@" | grep -q "online=true" && echo yes || echo no; }
i=0
for d in north south west east up down; do side_case north "$d" $((30 + 5 * i)) 20; i=$((i + 1)); done
i=0
for f in south west east up down; do side_case "$f" "$f" $((30 + 5 * i)) 28; i=$((i + 1)); done
side_case south north 55 28
w 60
i=0
for d in north south west east up down; do
  want=yes; [ "$d" = north ] && want=no
  same "facing=north, a powered cable on its $d side: joined=$want" "$(conn $((30 + 5 * i)) 104 20)" "$want"
  i=$((i + 1))
done
i=0
for f in south west east up down; do
  same "facing=$f, a powered cable on its front ($f): not joined" "$(conn $((30 + 5 * i)) 104 28)" no
  i=$((i + 1))
done
same "facing=south, a powered cable on its back (north): joined" "$(conn 55 104 28)" yes

section "merequester: sweep (3) hand placement faces the front back at the placer, vertical placements spin"
pad 86 4 118 30 100
cmd "gamemode creative"
for x in 90 96 102 108; do cmd "setblock $x 104 20 minecraft:stone"; done
place_from 90 south 90.5 104 23.5 90 104 20
check "looking north, the requester faces south" "$(c block 90 104 21)" "facing=south"
place_from 96 north 96.5 104 16.5 96 104 20
check "looking south, it faces north" "$(c block 96 104 19)" "facing=north"
place_from 102 east 105.5 104 20.5 102 104 20
check "looking west, it faces east" "$(c block 103 104 20)" "facing=east"
place_from 108 west 105.5 104 20.5 108 104 20
check "looking east, it faces west" "$(c block 107 104 20)" "facing=west"
cmd "setblock 90 104 24 minecraft:stone"; cmd "setblock 96 104 24 minecraft:stone"
place_from 90 up 90.5 107 25.4 90 104 24
check "looking down from above, it faces up" "$(c block 90 105 24)" "facing=up,spin=2"
place_from 96 up 96.5 107 23.2 96 104 24
check "looking down the other way round, it spins to the opposite top" "$(c block 96 105 24)" "facing=up,spin=0"
cmd "setblock 102 104 24 minecraft:stone"
place_from 102 down 102.5 100 24.3 102 104 24
check "looking up from below, it faces down" "$(c block 102 103 24)" "facing=down"
cmd "item replace entity @s hotbar.0 with minecraft:air"; w 3

section "merequester: sweep (4) fixture for the request rows"
pad 70 -4 110 12 100
c tp 78 101 8 >/dev/null; w 20
me_network 74 100 0
for x in 74 75 76; do cmd "setblock $x 100 2 ae2:fluix_glass_cable"; done
cmd "setblock 74 100 1 ae2:4k_crafting_storage"
cmd "setblock 76 100 1 ae2:pattern_provider"
cmd "setblock 77 100 1 ae2:molecular_assembler"
cmd 'item replace block 76 100 0 container.1 with ae2:fluid_storage_cell_64k[minecraft:custom_data={"ae2:cell":{a:[L;5000L],k:["~minecraft:water|0|0|"]}}] 1'
w 20
cmd 'item replace block 76 100 1 container.0 with ae2:crafting_pattern[minecraft:custom_data={"ae2:pattern":{in:["1*minecraft:oak_log|0|0|"],out:["4*minecraft:oak_planks|0|0|"]}}] 1'
cmd 'item replace block 76 100 1 container.1 with ae2:crafting_pattern[minecraft:custom_data={"ae2:pattern":{in:["1*minecraft:birch_log|0|0|"],out:["4*minecraft:birch_planks|0|0|"]}}] 1'
cmd 'item replace block 76 100 1 container.2 with ae2:processing_pattern[minecraft:custom_data={"ae2:pattern":{in:["1*minecraft:spruce_log|0|0|"],out:["2*minecraft:spruce_planks|0|0|"]}}] 1'
cmd 'item replace block 76 100 1 container.3 with ae2:crafting_pattern[minecraft:custom_data={"ae2:pattern":{in:["1*minecraft:jungle_log|0|0|"],out:["4*minecraft:jungle_planks|0|0|"]}}] 1'
cmd 'item replace block 76 100 1 container.4 with ae2:processing_pattern[minecraft:custom_data={"ae2:pattern":{in:["1*minecraft:oak_log|0|0|"],out:["1000*~minecraft:water|0|0|"]}}] 1'
w 10
me_online "sweep crafting CPU is online" 74 100 1
me_online "sweep pattern provider is online" 76 100 1
me_insert minecraft:oak_log 16
me_insert minecraft:spruce_log 4
me_insert minecraft:jungle_log 4
same "sweep: 16 oak logs are in ME storage" "$(me_count minecraft:oak_log)" "16"

section "merequester: sweep (5) missing ingredients detect, then retry once the logs arrive"
cmd 'setblock 75 100 3 merequester:requester[facing=south]{merequester_slots:[{state:1b,key:"minecraft:birch_planks|0|0|",amount:4L,batch:4L}]}'
w 20
me_online "sweep requester is online" 75 100 3
eventually "the slot is MISSING with no birch logs stored" 20 10 "status: 1b" req_slot 75 100 3 0
eventually "the requester block lights up (active=true)" 10 10 "active=true" c block 75 100 3
req_open 75 100 3
same "the screen is the ME Requester" "$(screen_title)" "ME Requester"
same "the MISSING icon is red" "$(rstatus_icon "$EVIDENCE_STEM-req-missing.png" 0)" red
same "the MISSING tooltip names the problem" "$(req_tip 155 "$(rrow_y 0)" req-missing-tip)" "Missing Ingredients"
c close >/dev/null; w 3
me_insert minecraft:birch_log 4
eventually "with birch logs stored the slot retries and leaves MISSING" 30 10 "status: [034]b" req_slot 75 100 3 0
eventually "four birch planks are crafted" 30 20 "^[4-9]$\|^[1-9][0-9]$" me_count minecraft:birch_planks
eventually "the slot settles back to idle" 30 10 "status: 0b" req_slot 75 100 3 0
eventually "the requester block goes dark again (active=false)" 20 10 "active=false" c block 75 100 3

section "merequester: sweep (6) batch size shapes each craft request"
cmd 'setblock 75 100 3 minecraft:air'; w 10
cmd 'setblock 75 100 3 merequester:requester[facing=south]{merequester_slots:[{state:1b,key:"minecraft:oak_planks|0|0|",amount:10L,batch:2L},{state:1b,key:"minecraft:jungle_planks|0|0|",amount:10L,batch:8L}]}'
eventually "batch 2 toward 10 oak planks: three 4-plank crafts reach 12" 30 20 "^12$" me_count minecraft:oak_planks
eventually "batch 8 toward 10 jungle planks: 8 then 16" 30 20 "^16$" me_count minecraft:jungle_planks
w 60
same "oak planks stop at 12 (not 16)" "$(me_count minecraft:oak_planks)" "12"
same "jungle planks stop at 16" "$(me_count minecraft:jungle_planks)" "16"

section "merequester: sweep (7) enabled checkbox, LINK status, locked inputs, cancelled link"
cmd 'setblock 75 100 3 minecraft:air'; w 5
cmd 'setblock 75 100 3 merequester:requester[facing=south]{merequester_slots:[{state:1b,key:"minecraft:spruce_planks|0|0|",amount:8L,batch:2L},{state:1b,key:"minecraft:stone|0|0|",amount:0L,batch:1L}]}'
eventually "the spruce slot reaches LINK (processing pattern, no machine to take it)" 30 10 "status: 4b" req_slot 75 100 3 0
OLD=$(req_slot 75 100 3 0 | grep -o 'link_id: "[0-9a-f]*"')
check "the saved slot holds a crafting link id" "$OLD" "link_id"
req_open 75 100 3
same "the LINK icon is blue" "$(rstatus_icon "$EVIDENCE_STEM-req-link.png" 0)" blue
same "the LINK tooltip says Crafting" "$(req_tip 155 "$(rrow_y 0)" req-link-tip)" "Crafting"
same "a locked row's tooltip says it is locked" "$(req_tip 9 "$(rrow_y 0)" req-locked-tip)" "Locked! Request in progress."
req_click 67 "$(rrow_y 0)" right; c type 99 >/dev/null; w 2
req_click 138 "$(rrow_y 0)"; w 5
check "typing a new amount while LINK changes nothing" "$(req_slot 75 100 3 0)" "amount: 8L"
req_click 16 "$(rrow_y 0)"; w 5
check "the enabled checkbox does nothing while LINK" "$(req_slot 75 100 3 0)" "state: 1b"
# The slot without a status: toggling an unlocked row works.
req_click 16 "$(rrow_y 1)"; w 5
eventually "the enabled checkbox turns an idle row off" 5 5 "state: 0b" req_slot 75 100 3 1
req_click 16 "$(rrow_y 1)"; w 5
eventually "and on again" 5 5 "state: 1b" req_slot 75 100 3 1
c close >/dev/null; w 3
c tp 74.5 100 5.5 >/dev/null; w 3; c look-at block 74 100 1 >/dev/null; w 3
c interact 74 100 1 >/dev/null; w 15
shot cpu-cancel
c click-at 336 227 >/dev/null; w 10
c close >/dev/null; w 3
eventually "after the CPU job is cancelled the slot drops its old link" 10 10 "^1$" bash -c "! echo '$(req_slot 75 100 3 0)' | grep -q '$OLD' && echo 1"
cmd 'setblock 75 100 3 minecraft:air'; w 10

section "merequester: sweep (8) fluid keys: stock check and request"
cmd 'setblock 74 100 3 merequester:requester[facing=south]{merequester_slots:[{state:1b,key:"~minecraft:water|0|0|",amount:3000L,batch:1000L}]}'
cmd 'setblock 76 100 3 merequester:requester[facing=south]{merequester_slots:[{state:1b,key:"~minecraft:water|0|0|",amount:8000L,batch:1000L}]}'
w 40
me_online "the water requester (3000 wanted, 5000 stored) is online" 74 100 3
eventually "5000 water stored for 8000 wanted: the fluid slot requests the craft (LINK)" 30 10 "status: 4b" req_slot 76 100 3 0
w 60
nocheck "3000 wanted with 5000 stored: the fluid slot never leaves idle" "$(req_slot 74 100 3 0)" "status: [1-5]b"
check "and its block stays dark" "$(c block 74 100 3)" "active=false"
check "the 8000 slot keeps its block lit" "$(c block 76 100 3)" "active=true"
cmd 'setblock 76 100 3 minecraft:air'; w 5

section "merequester: sweep (9) memory card copies the request slots between requesters"
cmd 'setblock 74 100 3 minecraft:air'; w 5
cmd 'setblock 74 100 3 merequester:requester[facing=south]{merequester_slots:[{state:1b,key:"minecraft:cobblestone|0|0|",amount:7L,batch:3L}]}'
cmd 'setblock 77 100 3 merequester:requester[facing=south]'
w 20
hand ae2:memory_card
c tp 74.5 100 6.5 >/dev/null; w 3; c look-at block 74 100 3 >/dev/null; w 3
c interact 74 100 3 --sneak >/dev/null; w 8
same "sneak-using the card on the first requester shows no screen" "$(screen_kind)" playing
c tp 77.5 100 6.5 >/dev/null; w 3; c look-at block 77 100 3 >/dev/null; w 3
c interact 77 100 3 >/dev/null; w 10
same "using the card on the second requester shows no screen" "$(screen_kind)" playing
check "the key was pasted" "$(req_slot 77 100 3 0)" "minecraft:cobblestone|0|0|"
check "the amount was pasted" "$(req_slot 77 100 3 0)" "amount: 7L"
check "the batch was pasted" "$(req_slot 77 100 3 0)" "batch: 3L"
nocheck "the pasted slot carries no crafting link" "$(req_slot 77 100 3 0)" "link_id"
cmd "item replace entity @s hotbar.0 with minecraft:air"; w 3
cmd 'setblock 74 100 3 minecraft:air'; cmd 'setblock 77 100 3 minecraft:air'

section "merequester: sweep (10) real crafting table recipes"
cmd "clear @s"; cmd "gamemode survival"
cmd "setblock 100 100 8 minecraft:crafting_table"
table_open 100 100 8
table_fill minecraft:iron_ingot ae2:interface minecraft:iron_ingot ae2:crafting_accelerator ae2:engineering_processor ae2:crafting_accelerator minecraft:copper_ingot minecraft:amethyst_shard minecraft:copper_ingot
c click-slot 200 >/dev/null; w 3
c click-slot 8 >/dev/null; w 3
c close >/dev/null; w 5
same "one ME Requester was crafted" "$(c inventory | python3 -c 'import json, sys; print(json.load(sys.stdin)["counts"].get("merequester:requester", 0))')" 1
table_open 100 100 8
table_fill ae2:monitor ae2:logic_processor merequester:requester
c click-slot 200 >/dev/null; w 3; c click-slot 7 >/dev/null; w 3
c close >/dev/null; w 5
same "one ME Requester Terminal was crafted" "$(c inventory | python3 -c 'import json, sys; print(json.load(sys.stdin)["counts"].get("merequester:requester_terminal", 0))')" 1

section "merequester: sweep (11) loot tables and the pickaxe tag"
cmd "clear @s"
cmd "setblock 92 100 12 merequester:requester[facing=south]"
cmd "setblock 96 100 12 merequester:requester_terminal[facing=north]"
w 10
for b in "92 100 12" "96 100 12"; do
  # shellcheck disable=SC2086
  check "$b is in minecraft:mineable/pickaxe" "$(say "execute if block $b #minecraft:mineable/pickaxe")" "passed"
done
cmd "item replace entity @s hotbar.0 with minecraft:iron_pickaxe"; w 3; c select 1 >/dev/null
c close >/dev/null 2>&1; stand_at 92.5 100 14.5
c break 92 100 12 > "$GAME_DIR.break1" 2>&1; w 10
check "mining the ME Requester with a pickaxe drops the ME Requester" "$(cat "$GAME_DIR.break1") $(tally)" "merequester:requester"
cmd "kill @e[type=item]"; w 5
stand_at 96.5 100 14.5
c break 96 100 12 > "$GAME_DIR.break2" 2>&1; w 10
check "mining the flat ME Requester Terminal drops the part item" "$(cat "$GAME_DIR.break2") $(tally)" "merequester:requester_terminal"
cmd "kill @e[type=item]"
cmd "gamemode creative"

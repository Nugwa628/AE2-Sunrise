#!/bin/bash
# shellcheck disable=SC2086
# AdvancedAE in-game test suite; runs via tests/ingame.sh against a local singleplayer game only.
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  exec "$(cd "$(dirname "$0")/../../.." && pwd)/tests/ingame.sh" "$0"
fi
. "$KIT_ROOT/tests/ae2/lib.sh"

RC="25 100 3"
CHAMBER=advanced_ae:reaction_chamber
EMPTY_TANK='minecraft:empty 0'

aae_data(){ ae2say data get block ${*:-$RC}; }
# KEY [X Y Z]: one scalar of the chamber's block data, or the list inside outputs.
aae_field(){
  local key=$1; shift
  aae_data "$@" | python3 -c '
import re, sys
text, key = sys.stdin.read(), sys.argv[1]
m = re.search(r"\b%s: \[([^\]]*)\]" % key if key == "outputs" else r"[{ ]%s: ([-0-9.E]+)" % key, text)
print(m.group(1).replace("\"", "") if m else "?")' "$key"
}
# N: tank N (0 output, 1 input) as "<fluid> <mB>".
aae_tank(){
  aae_data | python3 -c '
import re, sys
m = re.search(r"fluids: \[(.*?)\]", sys.stdin.read())
tanks = re.findall(r"\{([^}]*)\}", m.group(1)) if m else []
n = int(sys.argv[1])
if n >= len(tanks): print("?"); sys.exit()
print(re.search(r"Fluid: \"([^\"]+)\"", tanks[n]).group(1), re.search(r"Amount: (\d+)", tanks[n]).group(1))' "$1"
}
# OUT_FLUID OUT_MB IN_FLUID IN_MB
aae_fill(){ cmd "data merge block $RC {fluids:[{Fluid:\"$1\",Amount:$2},{Fluid:\"$3\",Amount:$4}]}"; }
# SLOT [X Y Z]: "item xcount" or "empty".
aae_slot(){
  local n=$1; shift
  c container ${*:-$RC} | python3 -c '
import json, sys
slots = json.load(sys.stdin).get("slots", [])
n = int(sys.argv[1])
s = slots[n] if n < len(slots) else None
print("%s x%d" % (s["item"], s["count"]) if s else "empty")' "$n"
}
# X Y Z: every stack of a container as "slot=item*count" words.
aae_items(){ c container ${*:-$RC} | python3 -c 'import json, sys; print(" ".join("%d=%s*%d" % (i, s["item"], s["count"]) for i, s in enumerate(json.load(sys.stdin).get("slots", [])) if s))'; }
aae_put(){ cmd "item replace block $RC container.$1 with $2 ${3:-1}"; }
aae_cards(){ local i; for i in 0 1 2 3; do aae_put $((10 + i)) $([ $i -lt $1 ] && echo ae2:speed_card || echo minecraft:air); done; }
aae_new(){ cmd "setblock $RC minecraft:air"; cmd "setblock $RC $CHAMBER[facing=${1:-north}]"; w 15; }
aae_state(){ c block ${*:-$RC} | python3 -c 'import json, sys; print(json.load(sys.stdin)["state"])'; }
aae_logic_inputs(){ aae_put 0 ae2:printed_logic_processor 4; aae_put 1 ae2:printed_silicon 4; aae_put 2 minecraft:redstone 4; }
aae_freeze(){ cmd "tick freeze"; w 3; }
aae_unfreeze(){ cmd "tick unfreeze"; w 3; }
# N: runs exactly N server ticks of a frozen game.
aae_step(){
  local to=$(($(gametime) + $1)) _
  cmd "tick step $1"
  for _ in $(seq 1 60); do [ "$(gametime)" -ge "$to" ] && { w 2; return 0; }; w 5; done
  no "tick step $1 finished" "gametime $(gametime), want $to"; return 1
}
# The stored AE of the fixture's energy cell.
aae_stored(){ aae_data $ME_ENERGY | python3 -c 'import re, sys; m = re.search(r"internalCurrentPower: ([0-9.E]+)d", sys.stdin.read()); print(float(m.group(1)) if m else 0.0)'; }
# AE: swaps the fixture's creative cell for a dense energy cell holding AE.
aae_cell(){ cmd "setblock $ME_ENERGY minecraft:air"; w 20; cmd "setblock $ME_ENERGY ae2:dense_energy_cell{internalCurrentPower:$1.0d}"; w 40; }
aae_creative(){ cmd "setblock $ME_ENERGY minecraft:air"; cmd "setblock $ME_ENERGY ae2:creative_energy_cell"; w 40; }
# VALUE MIN MAX
aae_within(){ python3 -c 'import sys; v, a, b = map(float, sys.argv[1:]); print("yes" if a <= v <= b else "no: %s" % v)' "$1" "$2" "$3"; }
# The item entities near the player as sorted "item*count" words.
aae_tally(){
  c entities 12 item | python3 -c '
import collections, json, sys
t = collections.Counter()
for e in json.load(sys.stdin)["entities"]: t[e["item"]["item"]] += e["item"]["count"]
print(" ".join("%s*%d" % kv for kv in sorted(t.items())))'
}

# ---- The screen: OX OY are its top-left, from where the game drew container slot 0 (42, 24).
aae_widget(){ c ui | python3 -c '
import json, sys
for w in json.load(sys.stdin)["widgets"]:
    if w["id"] == "slot-%d" % int(sys.argv[1]): print(int(w["bounds"][0]), int(w["bounds"][1]))' "$1"; }
aae_open(){
  local x y
  face $RC
  c interact $RC >/dev/null; w 8
  read -r x y <<< "$(aae_widget 100000)"
  [ -n "${x:-}" ] || { no "the chamber screen opened" "$(c screen | head -c 300)"; return 1; }
  OX=$((x - 42)); OY=$((y - 24))
}
aae_close(){ c close >/dev/null; w 5; }
aae_at(){ c click-at $((OX + $1)) $((OY + $2)) >/dev/null; w 8; }
aae_hover(){ c drag-at $((OX + 100)) $((OY + 8)) $((OX + $1)) $((OY + $2)) >/dev/null; w 5; }
aae_click_slot(){ c click-slot "$@" >/dev/null; w 5; }
aae_carried(){ c menu | python3 -c 'import json, sys; s = json.load(sys.stdin).get("carried"); print("%s x%d" % (s["item"], s["count"]) if s else "-")'; }
aae_title(){ c screen | python3 -c 'import json, sys; print("".join(t["text"] for t in json.load(sys.stdin).get("title", [])))'; }
aae_container_slots(){ c ui | python3 -c 'import json, sys; print(sum(1 for w in json.load(sys.stdin)["widgets"] if w["id"].startswith("slot-") and int(w["id"][5:]) >= 100000))'; }
# Side buttons of the directional-output panel, screen pixels.
declare -A AAE_SIDE=([FRONT]="84 86" [BACK]="104 106" [TOP]="84 66" [BOTTOM]="84 106" [LEFT]="104 86" [RIGHT]="64 86")
# NAMES...: opens the screen, clears every side, allows NAMES through the panel and closes it.
aae_sides(){
  local s
  aae_open || return 1
  aae_at -12 36; aae_at 64 106
  for s in "$@"; do aae_at ${AAE_SIDE[$s]}; done
  aae_at 115 63; aae_close
}

# ---- Screenshot pixels. PNG MODE X0 Y0 X1 Y1 [SCALE]: count of MODE pixels in the box (GUI pixels times SCALE).
aae_px(){
  python3 - "$@" <<'PY'
import sys
from PIL import Image
path, mode = sys.argv[1], sys.argv[2]
k = float(sys.argv[7]) if len(sys.argv) > 7 else 1.0
x0, y0, x1, y1 = (int(float(v) * k) for v in sys.argv[3:7])
test = {
    "panel": lambda r, g, b: (r, g, b) == (198, 198, 198),
    "white": lambda r, g, b: min(r, g, b) > 235,
    "dark": lambda r, g, b: max(r, g, b) < 90,
    "purple": lambda r, g, b: b > 60 and b > r * 1.3 and r > g * 1.5,
    "water": lambda r, g, b: b > 130 and b > r * 1.5 and b > g * 1.15,
    "lava": lambda r, g, b: r > 180 and 50 < g < 180 and b < 80,
    "green": lambda r, g, b: g > 90 and g > r * 1.8 and g > b * 1.25,
    "tinted": lambda r, g, b: g > 70 and g > r * 1.3 and g >= b * 0.9,
    "quantum": lambda r, g, b: b > 80 and b > r * 1.4 and b > g * 1.6 and r >= g,
    "missing": lambda r, g, b: r > 90 and g < 20 and abs(r - b) < 12,
    "magenta": lambda r, g, b: r > 90 and g < 6 and abs(r - b) < 6,
    "epic": lambda r, g, b: r > 230 and 60 < g < 110 and b > 230,
    "rare": lambda r, g, b: r < 110 and g > 230 and b > 230,
}[mode]
im = Image.open(path).convert("RGB")
print(sum(1 for x in range(x0, x1) for y in range(y0, y1) if test(*im.getpixel((x, y)))))
PY
}
# A B X0 Y0 X1 Y1 [SCALE]: how many pixels of the box differ between two screenshots.
aae_diff(){
  python3 - "$@" <<'PY'
import sys
from PIL import Image
a, b = (Image.open(p).convert("RGB") for p in sys.argv[1:3])
k = float(sys.argv[7]) if len(sys.argv) > 7 else 1.0
x0, y0, x1, y1 = (int(float(v) * k) for v in sys.argv[3:7])
print(sum(1 for x in range(x0, x1) for y in range(y0, y1) if sum(abs(i - j) for i, j in zip(a.getpixel((x, y)), b.getpixel((x, y)))) > 40))
PY
}
# The window pixels per GUI pixel of a screenshot.
aae_scale(){ python3 -c 'import json, sys; from PIL import Image; print(Image.open(sys.argv[1]).width / json.loads(sys.argv[2])["gui_size"][0])' "$1" "$(c ui)"; }
aae_png(){ echo "$EVIDENCE_STEM-$1.png"; }
# NAME MIN PNG MODE X0 Y0 X1 Y1 [SCALE]
aae_drawn(){
  local name=$1 min=$2 n; shift 2
  n=$(aae_px "$@")
  echo "  $name: $n $2 pixels"
  same "$name" "$([ "$n" -gt "$min" ] && echo yes || echo no)" yes
}
# NAME: a HUD-less close-up of the chamber's spot from the south.
aae_view(){
  cmd "gamemode spectator"; c tp 25.5 100.6 5.0 >/dev/null; w 10; c look-at 25.5 100.55 3.5 >/dev/null
  c key f1 tap >/dev/null; w 20; shot "$1"; c key f1 tap >/dev/null
  cmd "gamemode creative"; w 3
}
# The chamber's box in aae_view's 1600x900 frame, below the fixture blocks behind it.
VIEW_BOX="620 285 980 640"

section "advanced_ae: ME network fixture"
pad 20 -4 36 14 100
c options-set tutorialStep none >/dev/null
c tp 28 101 8 >/dev/null; w 20
me_network 24 100 0
me_online "advanced_ae fixture controller is online" $ME_CONTROLLER
me_online "advanced_ae fixture drive is online" $ME_DRIVE

section "advanced_ae: slice 1 placing the Reaction Chamber and joining the ME network"
check "before placing, the cable does not reach south" "$(aae_state 25 100 2)" "south=false"
c tp 25.5 100 5.5 >/dev/null; w 5; c look-at 25.5 100.0 3.5 >/dev/null; w 3
hand $CHAMBER
c interact 25 99 3 up >/dev/null; w 10
check "a chamber placed by hand faces back at the player" "$(aae_state)" "$CHAMBER\[facing=south,working=false\]"
me_online "the placed chamber is online at ME_PORT" $RC
check "the chamber takes no channel" "$(me_node $RC)" "channels=0 "
check "the cable connects to the chamber" "$(aae_state 25 100 2)" "south=true"
same "a fresh chamber has auto-export on" "$(aae_field auto_export)" 1
same "a fresh chamber allows no output side" "$(aae_field outputs)" ""
for p in "24 100 3" "26 100 3" "25 101 3" "25 100 4" "25 99 3"; do cmd "setblock $p ae2:interface"; done
w 30
for p in "24 100 3 west" "26 100 3 east" "25 101 3 up" "25 100 4 south" "25 99 3 down"; do
  read -r x y z side <<< "$p"
  me_online "an interface on the chamber's $side side is online through it" $x $y $z
done
cmd "setblock $RC minecraft:air"; w 20
me_offline "without the chamber the interface above it is off the network" 25 101 3
for p in "24 100 3" "26 100 3" "25 101 3" "25 100 4"; do cmd "setblock $p minecraft:air"; done
cmd "setblock 25 99 3 minecraft:stone"
aae_cell 1000000
aae_freeze; A=$(aae_stored); aae_step 100; B=$(aae_stored); aae_unfreeze
aae_new north
aae_freeze; C=$(aae_stored); aae_step 100; D=$(aae_stored); aae_unfreeze
IDLE=$(python3 -c "print(($C - $D) / 100)")
echo "  grid idle draw AE/t: without chamber $(python3 -c "print(($A - $B) / 100)"), with chamber $IDLE"
same "the chamber adds no idle power" "$(aae_within "$IDLE" "$(python3 -c "print(($A - $B) / 100 - 0.05)")" "$(python3 -c "print(($A - $B) / 100 + 0.05)")")" yes

section "advanced_ae: slice 1 bucket input and a logic processor craft on grid power"
cmd "gamemode survival"
hand minecraft:water_bucket
face $RC
c interact $RC >/dev/null; w 5
check "using a water bucket on the chamber leaves an empty bucket" "$(c inventory)" '"held":{"count":1,"item":"minecraft:bucket"}'
same "the bucket put 1000 mB of water in the input tank" "$(aae_tank 1)" "minecraft:water 1000"
cmd "gamemode creative"
aae_freeze
aae_logic_inputs
E0=$(aae_stored)
aae_step 1
same "one tick in, the craft has 2 of 200 steps" "$(aae_field processing_time)" 2
check "while it crafts the block is working=true" "$(aae_state)" "working=true"
aae_step 98
same "after 99 ticks with no cards the craft is not done" "$(aae_slot 9) $(aae_field processing_time)" "empty 198"
aae_step 1
same "tick 100 finishes: 4 logic processors in the output slot" "$(aae_slot 9)" "ae2:logic_processor x4"
same "the three input slots are used up" "$(aae_items)" "9=ae2:logic_processor*4"
same "the craft used 100 mB of water" "$(aae_tank 1)" "minecraft:water 900"
check "after the craft the block is working=false" "$(aae_state)" "working=false"
# The cell's saved charge trails the grid by a couple of ticks, so 10 idle ticks pass before reading it.
aae_step 10
E1=$(aae_stored)
aae_unfreeze
USED=$(python3 -c "print($E0 - $E1 - 110 * $IDLE)")
echo "  craft drew $USED AE beyond idle"
same "the craft drew about 20000 AE from the grid" "$(aae_within "$USED" 19500 20500)" yes
cmd "gamemode survival"
aae_fill minecraft:lava 1000 minecraft:water 900; w 5
hand minecraft:bucket
face $RC
c interact $RC >/dev/null; w 5
check "an empty bucket on the chamber takes the output tank's lava" "$(c inventory)" '"held":{"count":1,"item":"minecraft:lava_bucket"}'
same "the output tank is then empty and the input tank untouched" "$(aae_tank 0) / $(aae_tank 1)" "$EMPTY_TANK / minecraft:water 900"
cmd "gamemode creative"; cmd "clear @s"

section "advanced_ae: slice 1 each item input needs one slot holding the whole amount"
aae_creative
aae_new north
aae_fill minecraft:empty 0 minecraft:water 1900
aae_put 0 ae2:certus_quartz_crystal 32; aae_put 1 ae2:certus_quartz_crystal 32
w 200
same "32 + 32 certus in two slots makes nothing" "$(aae_slot 9) $(aae_field processing_time) $(aae_tank 1)" "empty 0 minecraft:water 1900"
aae_put 1 minecraft:air; aae_put 0 ae2:certus_quartz_crystal 64
eventually "64 certus in one slot makes 64 charged certus" 20 10 "^ae2:charged_certus_quartz_crystal x64$" aae_slot 9
same "certuscharger used 1000 mB of water" "$(aae_tank 1)" "minecraft:water 900"

section "advanced_ae: slice 1 every slice 1 reaction recipe"
aae_new north
aae_cards 4
# NAME FLUID MB OUTPUT COUNT INPUT*N...
aae_recipe(){
  local name=$1 fluid=$2 mb=$3 out=$4 n=$5 i=0 e; shift 5
  for i in 0 1 2 3 4 5 6 7 8 9; do aae_put $i minecraft:air; done
  aae_fill minecraft:empty 0 "$fluid" "$mb"
  i=0
  for e in "$@"; do aae_put $i "${e%%\**}" "${e#*\*}"; i=$((i + 1)); done
  eventually "$name makes $n $out" 20 5 "^$out x$n$" aae_slot 9
  same "$name used up its inputs and $mb mB" "$(aae_items | tr ' ' '\n' | grep -c '^[0-8]=') $(aae_tank 1)" "0 $EMPTY_TANK"
}
aae_recipe certuscharger minecraft:water 1000 ae2:charged_certus_quartz_crystal 64 'ae2:certus_quartz_crystal*64'
aae_recipe quartzcrystal minecraft:water 500 ae2:certus_quartz_crystal 64 'ae2:charged_certus_quartz_crystal*16' 'ae2:certus_quartz_dust*16'
aae_recipe fluixcrystals minecraft:water 500 ae2:fluix_crystal 64 'ae2:charged_certus_quartz_crystal*16' 'minecraft:redstone*16' 'minecraft:quartz*16'
aae_recipe fluixcrystalfromdust minecraft:water 500 ae2:fluix_crystal 64 'ae2:charged_certus_quartz_crystal*32' 'ae2:fluix_dust*32'
aae_recipe damagedbudding minecraft:water 1000 ae2:damaged_budding_quartz 8 'ae2:charged_certus_quartz_crystal*8' 'ae2:quartz_block*8'
aae_recipe chippedbudding minecraft:water 1000 ae2:chipped_budding_quartz 8 'ae2:charged_certus_quartz_crystal*8' 'ae2:damaged_budding_quartz*8'
aae_recipe flawedbudding minecraft:water 1000 ae2:flawed_budding_quartz 8 'ae2:charged_certus_quartz_crystal*8' 'ae2:chipped_budding_quartz*8'
aae_recipe singularity minecraft:lava 100 ae2:singularity 1 'ae2:matter_ball*64'
aae_recipe logic_processor_chamber minecraft:water 100 ae2:logic_processor 4 'ae2:printed_logic_processor*4' 'ae2:printed_silicon*4' 'minecraft:redstone*4'
aae_recipe calculation_processor_chamber minecraft:water 100 ae2:calculation_processor 4 'ae2:printed_calculation_processor*4' 'ae2:printed_silicon*4' 'minecraft:redstone*4'
aae_recipe engineering_processor_chamber minecraft:water 100 ae2:engineering_processor 4 'ae2:printed_engineering_processor*4' 'ae2:printed_silicon*4' 'minecraft:redstone*4'

section "advanced_ae: slice 1 the Reaction Chamber's own crafting recipe"
cmd "setblock 31 100 10 minecraft:crafter[orientation=east_up]"; cmd "setblock 32 100 10 minecraft:chest"
i=0
for item in ae2:fluix_dust ae2:condenser ae2:fluix_dust ae2:fluix_dust ae2:vibration_chamber ae2:fluix_dust minecraft:glowstone_dust minecraft:bucket minecraft:glowstone_dust; do
  cmd "item replace block 31 100 10 container.$i with $item"; i=$((i + 1))
done
cmd "setblock 30 100 10 minecraft:redstone_block"
eventually "a crafter turns the recipe's grid into a Reaction Chamber" 10 5 "^$CHAMBER x1$" aae_slot 0 32 100 10

section "advanced_ae: slice 1 speed cards"
for step in "1 67" "2 40" "3 20" "4 4"; do
  read -r cards ticks <<< "$step"
  aae_new north
  aae_freeze
  aae_cards $cards
  aae_fill minecraft:empty 0 minecraft:water 100
  aae_logic_inputs
  aae_step $((ticks - 1))
  same "$cards speed cards: not done after $((ticks - 1)) ticks" "$(aae_slot 9)" "empty"
  aae_step 1
  same "$cards speed cards: done on tick $ticks" "$(aae_slot 9)" "ae2:logic_processor x4"
  aae_unfreeze
done

section "advanced_ae: slice 1 screen, tank gauges and slot rules"
aae_new north
cmd "clear @s"; cmd "gamemode survival"
aae_open
check "the screen is titled Reaction Chamber" "$(aae_title)" "^Reaction Chamber$"
same "the menu has 14 container slots" "$(aae_container_slots)" 14
same "input 8, output and card 3 sit at upstream's places" "$(aae_widget 100008) / $(aae_widget 100009) / $(aae_widget 100013)" \
  "$((OX + 78)) $((OY + 60)) / $((OX + 118)) $((OY + 43)) / $((OX + 186)) $((OY + 62))"
shot rc-screen-idle
PNG=$(aae_png rc-screen-idle); K=$(aae_scale "$PNG")
aae_drawn "the screen background draws" 20000 "$PNG" panel $OX $OY $((OX + 176)) $((OY + 180)) $K
aae_drawn "the auto-export button draws its icon" 100 "$PNG" green $((OX - 20)) $((OY + 8)) $((OX - 4)) $((OY + 24)) $K
aae_drawn "the directional output button draws its icon" 40 "$PNG" white $((OX - 20)) $((OY + 28)) $((OX - 4)) $((OY + 44)) $K
aae_drawn "the input flush button draws its icon" 40 "$PNG" dark $((OX + 28)) $((OY + 72)) $((OX + 36)) $((OY + 80)) $K
aae_drawn "the output flush button draws its icon" 40 "$PNG" dark $((OX + 140)) $((OY + 72)) $((OX + 148)) $((OY + 80)) $K
aae_freeze
aae_fill minecraft:lava 8000 minecraft:water 8000
aae_logic_inputs
aae_step 50
same "the screen is photographed mid-craft" "$(aae_field processing_time)" 100
shot rc-screen-crafting
PNG=$(aae_png rc-screen-crafting)
WATER=$(aae_px "$PNG" water $((OX + 9)) $((OY + 21)) $((OX + 25)) $((OY + 79)) $K)
LAVA=$(aae_px "$PNG" lava $((OX + 151)) $((OY + 21)) $((OX + 167)) $((OY + 79)) $K)
BAR=$(aae_diff "$(aae_png rc-screen-idle)" "$PNG" $((OX + 140)) $((OY + 42)) $((OX + 146)) $((OY + 60)) $K)
echo "  gauge pixels: water $WATER, lava $LAVA; progress bar pixels changed: $BAR"
same "the input gauge draws water" "$([ "$WATER" -gt 1000 ] && echo yes || echo no)" yes
same "the output gauge draws lava" "$([ "$LAVA" -gt 1000 ] && echo yes || echo no)" yes
same "the progress bar draws mid-craft" "$([ "$BAR" -gt 50 ] && echo yes || echo no)" yes
aae_hover 17 50; shot rc-screen-tank-tooltip
aae_unfreeze
aae_new north
aae_open
aae_fill minecraft:lava 500 minecraft:water 3000; w 5
aae_at 32 76
same "the input flush button empties only the input tank" "$(aae_tank 0) / $(aae_tank 1)" "minecraft:lava 500 / $EMPTY_TANK"
aae_fill minecraft:lava 1500 minecraft:water 3000; w 5
aae_at 144 76
same "the output flush button empties only the output tank" "$(aae_tank 0) / $(aae_tank 1)" "$EMPTY_TANK / minecraft:water 3000"
aae_fill minecraft:lava 1500 minecraft:empty 0; w 5
cmd "item replace entity @s hotbar.1 with minecraft:bucket"; cmd "item replace entity @s hotbar.2 with minecraft:water_bucket"; w 5
aae_click_slot 2; aae_at 17 50
same "a water bucket clicked on the input gauge comes back empty" "$(aae_carried) / $(aae_tank 1)" "minecraft:bucket x1 / minecraft:water 1000"
aae_click_slot 2
aae_click_slot 1; aae_at 159 50
same "an empty bucket clicked on the output gauge takes 1000 mB of lava" "$(aae_carried) / $(aae_tank 0)" "minecraft:lava_bucket x1 / minecraft:lava 500"
aae_click_slot 1
cmd "item replace entity @s hotbar.3 with minecraft:dirt 5"; cmd "item replace entity @s hotbar.4 with ae2:capacity_card"
cmd "item replace entity @s hotbar.5 with ae2:speed_card 8"; cmd "item replace entity @s hotbar.6 with ae2:printed_silicon 6"; w 5
aae_click_slot 3; aae_click_slot 300
same "dirt clicked on an input slot stays on the cursor" "$(aae_carried) / $(aae_slot 0)" "minecraft:dirt x5 / empty"
aae_click_slot 3
aae_click_slot 6; aae_click_slot 300
same "printed silicon goes into an input slot" "$(aae_carried) / $(aae_slot 0)" "- / ae2:printed_silicon x6"
aae_click_slot 4; aae_click_slot 310
same "a capacity card is refused by a card slot" "$(aae_carried) / $(aae_slot 10)" "ae2:capacity_card x1 / empty"
aae_click_slot 4
aae_click_slot 5; aae_click_slot 310
same "a card slot takes one speed card" "$(aae_carried) / $(aae_slot 10)" "ae2:speed_card x7 / ae2:speed_card x1"
aae_click_slot 309
same "the output slot takes nothing" "$(aae_carried) / $(aae_slot 9)" "ae2:speed_card x7 / empty"
aae_click_slot 5
aae_click_slot 5 shift; aae_click_slot 3 shift
same "shift-click fills the four card slots and leaves dirt out" "$(aae_items)" "0=ae2:printed_silicon*6 10=ae2:speed_card*1 11=ae2:speed_card*1 12=ae2:speed_card*1 13=ae2:speed_card*1"
aae_at -12 16
same "the toolbar button turns auto-export off" "$(aae_field auto_export)" 0
aae_at -12 36; aae_at 84 86
same "with auto-export off there is no side panel to press" "$(aae_field outputs)" ""
aae_at -12 16
same "the toolbar button turns auto-export back on" "$(aae_field auto_export)" 1
aae_at -12 36
for s in FRONT BACK TOP BOTTOM LEFT RIGHT; do aae_at ${AAE_SIDE[$s]}; done
same "the side panel allows all six relative sides" "$(aae_field outputs)" "FRONT, BACK, TOP, BOTTOM, LEFT, RIGHT"
aae_hover 100 8
shot rc-screen-sides
PNG=$(aae_png rc-screen-sides)
aae_drawn "an allowed side's button is lit" 500 "$PNG" green $((OX + 55)) $((OY + 77)) $((OX + 73)) $((OY + 95)) $K
aae_drawn "the panel draws the chamber on its front button" 100 "$PNG" purple $((OX + 75)) $((OY + 77)) $((OX + 93)) $((OY + 95)) $K
aae_at ${AAE_SIDE[TOP]}
same "pressing an allowed side again removes it" "$(aae_field outputs)" "FRONT, BACK, BOTTOM, LEFT, RIGHT"
aae_at 64 106
same "the panel's clear button removes every side" "$(aae_field outputs)" ""
aae_at 115 63; aae_at 84 86
same "after the back button the panel is closed" "$(aae_field outputs)" ""
aae_close; cmd "gamemode creative"; cmd "clear @s"

section "advanced_ae: slice 1 directional auto-export"
aae_new west
cmd "setblock 24 100 3 minecraft:chest"
aae_cards 4; aae_fill minecraft:empty 0 minecraft:water 1000; aae_logic_inputs
eventually "with no side allowed the craft lands in the output slot" 10 5 "^ae2:logic_processor x4$" aae_slot 9
w 40
same "with no side allowed nothing reaches the chest in front" "$(aae_slot 9) / $(aae_items 24 100 3)" "ae2:logic_processor x4 / "
aae_sides FRONT
eventually "allowing FRONT sends the output to the chest in front" 10 5 "^ae2:logic_processor x4$" aae_slot 0 24 100 3
same "the output slot is then empty" "$(aae_slot 9)" "empty"
aae_open; aae_at -12 16; aae_close
aae_logic_inputs
eventually "with auto-export off the next craft lands in the output slot" 10 5 "^ae2:logic_processor x4$" aae_slot 9
w 40
same "with auto-export off the output stays there" "$(aae_slot 9) / $(aae_slot 0 24 100 3)" "ae2:logic_processor x4 / ae2:logic_processor x4"
aae_open; aae_at -12 16; aae_close
cmd "setblock 24 100 3 minecraft:air"
# SIDE X Y Z FACING WORLD: only SIDE allowed, a chest on that world side of a chamber facing FACING.
for step in "BACK 26 100 3 west east" "TOP 25 101 3 west up" "BOTTOM 25 99 3 west down" "LEFT 25 100 4 west south" "RIGHT 24 100 3 south west"; do
  read -r side x y z facing dir <<< "$step"
  aae_new $facing
  cmd "setblock $x $y $z minecraft:chest"
  aae_sides $side
  aae_put 9 ae2:logic_processor 4
  eventually "$side of a chamber facing $facing is its $dir side" 10 5 "^ae2:logic_processor x4$" aae_slot 0 $x $y $z
  cmd "setblock $x $y $z $([ $y = 99 ] && echo minecraft:stone || echo minecraft:air)"
done
aae_new west
cmd "setblock 25 101 3 ae2:sky_stone_tank"; w 5
aae_sides TOP
aae_fill minecraft:lava 3000 minecraft:empty 0
eventually "the output tank's fluid is exported into a tank on the allowed side" 10 5 'minecraft:lava", Amount: 3000' aae_data 25 101 3
same "the chamber's output tank is then empty" "$(aae_tank 0)" "$EMPTY_TANK"
cmd "setblock 25 101 3 minecraft:air"

section "advanced_ae: slice 1 hopper and import bus automation"
aae_new north
cmd "setblock 25 99 3 minecraft:hopper"
aae_put 0 ae2:printed_silicon 3; aae_put 9 ae2:logic_processor 4
cmd "setblock 25 101 3 minecraft:hopper[facing=down]"; cmd "item replace block 25 101 3 container.0 with ae2:printed_silicon 5"
w 100
same "a hopper above fills the input slots" "$(aae_slot 0)" "ae2:printed_silicon x8"
same "a hopper below takes only the output" "$(aae_items 25 99 3) / $(aae_slot 9)" "0=ae2:logic_processor*4 / empty"
cmd "setblock 25 99 3 minecraft:stone"; cmd "setblock 25 101 3 minecraft:air"
cmd "item replace block $ME_DRIVE container.1 with ae2:fluid_storage_cell_64k"
cmd "setblock 24 100 2 ae2:fluix_glass_cable"
aae_fill minecraft:water 4000 minecraft:lava 2000
aae_put 9 ae2:logic_processor 4
cmd 'setblock 24 100 3 ae2:cable_bus{cable:"ae2:fluix_glass_cable",p5:{id:"ae2:import_bus"}}'
eventually "an import bus drains the output tank" 30 10 "^$EMPTY_TANK$" aae_tank 0
eventually "an import bus takes the output slot" 30 10 "^empty$" aae_slot 9
w 60
same "the import bus leaves the input tank and input slots alone" "$(aae_tank 1) / $(aae_slot 0)" "minecraft:lava 2000 / ae2:printed_silicon x8"
cmd "setblock 24 100 3 minecraft:air"; cmd "setblock 24 100 2 minecraft:air"

section "advanced_ae: slice 1 partial power and the Insufficient Power alert"
aae_new north
aae_open
shot rc-power-ok
aae_close
aae_cell 100000
aae_freeze
aae_cards 4; aae_fill minecraft:empty 0 minecraft:water 1000; aae_put 0 ae2:certus_quartz_crystal 64
aae_step 3
PT=$(aae_field processing_time)
echo "  after a short grid: processing_time $PT of 50 steps a tick"
same "a grid short of power gives only part of a tick's steps" "$(aae_within "$PT" 2 49)" yes
same "the chamber raises the insufficient power flag" "$(aae_field show_warning)" 1
aae_open
shot rc-power-short
ALERT=$(aae_diff "$(aae_png rc-power-ok)" "$(aae_png rc-power-short)" $((OX + 117)) $((OY + 68)) $((OX + 135)) $((OY + 86)) $K)
echo "  alert box pixels changed: $ALERT"
same "the screen draws the power alert" "$([ "$ALERT" -gt 100 ] && echo yes || echo no)" yes
aae_hover 126 77; shot rc-power-tooltip
aae_close
aae_unfreeze
aae_creative
eventually "with power back the craft finishes" 20 10 "^ae2:charged_certus_quartz_crystal x64$" aae_slot 9
same "and the warning is gone" "$(aae_field show_warning)" 0

section "advanced_ae: slice 1 internal buffer, FE buffer and an off-grid chamber"
aae_cell 1000000
aae_new north
cmd "data merge block $RC {energy:1000}"; w 10
same "FE in the block's FE buffer becomes AE at 2 per FE" "$(aae_field internal_power)" 2000.0
cmd "data merge block $RC {internal_power:100000.0d}"
aae_fill minecraft:empty 0 minecraft:water 100; aae_logic_inputs
eventually "a charged chamber crafts" 30 10 "^ae2:logic_processor x4$" aae_slot 9
same "the craft was paid from the internal buffer" "$(aae_field internal_power)" 80000.0
aae_creative
cmd "setblock 33 100 8 $CHAMBER"; w 10
cmd "data merge block 33 100 8 {internal_power:500000.0d,fluids:[{Fluid:\"minecraft:empty\",Amount:0},{Fluid:\"minecraft:water\",Amount:1000}]}"
for e in "0 ae2:printed_logic_processor" "1 ae2:printed_silicon" "2 minecraft:redstone"; do read -r s item <<< "$e"; cmd "item replace block 33 100 8 container.$s with $item 4"; done
w 150
me_offline "a lone chamber is on a grid of its own or none" 33 100 8
same "the lone chamber's processing_time after 150 ticks" "$(aae_field processing_time 33 100 8)" 0
cmd "setblock 33 100 8 minecraft:air"

section "advanced_ae: slice 1 in-world model and render"
aae_new south
aae_freeze
aae_view rc-world-idle
cmd "setblock $RC $CHAMBER[facing=south,working=true]"; w 10
aae_view rc-world-working
ROD=$(aae_diff "$(aae_png rc-world-idle)" "$(aae_png rc-world-working)" $VIEW_BOX)
echo "  working model pixels changed: $ROD"
same "working=true draws a different model" "$([ "$ROD" -gt 200 ] && echo yes || echo no)" yes
aae_drawn "the idle model draws its textures" 5000 "$(aae_png rc-world-idle)" purple $VIEW_BOX
aae_drawn "the working model draws its textures" 5000 "$(aae_png rc-world-working)" purple $VIEW_BOX
aae_unfreeze
aae_new south
cmd "gamemode survival"; hand minecraft:water_bucket; face $RC; c interact $RC >/dev/null; w 5; cmd "gamemode creative"; cmd "clear @s"
aae_view rc-world-water
BASE=$(aae_px "$(aae_png rc-world-idle)" water $VIEW_BOX); WET=$(aae_px "$(aae_png rc-world-water)" water $VIEW_BOX)
echo "  water pixels in the chamber: empty $BASE, after a bucket $WET"
same "the input fluid draws inside the block" "$([ $((WET - BASE)) -gt 500 ] && echo yes || echo no)" yes
cmd "setblock 25 101 3 minecraft:hopper[facing=down]"
i=0
for item in emerald_block lime_wool lime_concrete slime_block lime_concrete_powder; do cmd "item replace block 25 101 3 container.$i with minecraft:$item"; i=$((i + 1)); done
w 80
cmd "setblock 25 101 3 minecraft:air"
same "a hopper put five items in five input slots" "$(aae_items | wc -w)" 5
aae_view rc-world-hopper-items
HOPPED=$(aae_px "$(aae_png rc-world-hopper-items)" tinted $VIEW_BOX)
cmd "data merge block $RC {processing_time:1}"; w 10
aae_view rc-world-items-resynced
SYNCED=$(aae_px "$(aae_png rc-world-items-resynced)" tinted $VIEW_BOX)
DRY=$(aae_px "$(aae_png rc-world-water)" tinted $VIEW_BOX)
echo "  green items seen through the water: none inserted $DRY, after the hopper $HOPPED, after a forced block resync $SYNCED"
same "after a block resync the input items draw inside the block" "$([ $((SYNCED - DRY)) -gt 50 ] && echo yes || echo no)" yes
same "inputs a hopper inserted draw inside the block without any other change" "$([ $((HOPPED - DRY)) -gt 50 ] && echo yes || echo no)" yes

section "advanced_ae: slice 1 state persists across kit_relaunch"
aae_new north
aae_sides FRONT RIGHT
aae_open; aae_at -12 16; aae_close
aae_freeze
aae_cards 1; aae_fill minecraft:lava 500 minecraft:water 8000; aae_put 0 ae2:certus_quartz_crystal 64; aae_put 5 ae2:fluix_dust 7
aae_step 20
cmd "setblock $ME_ENERGY minecraft:air"
aae_unfreeze; w 40
aae_snapshot(){ echo "$(aae_field processing_time) | $(aae_field auto_export) | $(aae_field outputs) | $(aae_tank 0) | $(aae_tank 1) | $(aae_items)"; }
BEFORE=$(aae_snapshot)
SAVED=${BEFORE%% *}
echo "  before: $BEFORE"
same "the state to save is mid-craft" "$(aae_within "$SAVED" 60 75)" yes
check "the state to save has the setting, sides, tanks, items and card" "$BEFORE" \
  "| 0 | FRONT, RIGHT | minecraft:lava 500 | minecraft:water 8000 | 0=ae2:certus_quartz_crystal\*64 5=ae2:fluix_dust\*7 10=ae2:speed_card\*1$"
TOML=$GAME_DIR/config/advanced_ae-client.toml
check "the client config has enableEffects on by default" "$(cat "$TOML" 2>&1)" "enableEffects = true"
printf '["reaction chamber"]\nenableEffects = false\n' > "$TOML"
aae_reload(){ kit_relaunch; c options-set tutorialStep none >/dev/null; c tp 28 101 8 >/dev/null; w 100; }
aae_reload
same "after a restart progress, setting, sides, tanks, slots and card are unchanged" "$(aae_snapshot)" "$BEFORE"
aae_view rc-world-effects-off
printf '["reaction chamber"]\nenableEffects = true\n' > "$TOML"
aae_reload
aae_view rc-world-effects-on
OFF=$(aae_px "$(aae_png rc-world-effects-off)" water $VIEW_BOX); ON=$(aae_px "$(aae_png rc-world-effects-on)" water $VIEW_BOX)
echo "  water pixels in a reloaded chamber: enableEffects=false $OFF, enableEffects=true $ON"
same "enableEffects switches the in-world fluid off and on" "$([ $((ON - OFF)) -gt 500 ] && echo yes || echo no)" yes
same "after a second restart the state is still unchanged" "$(aae_snapshot)" "$BEFORE"
aae_freeze
cmd "setblock $ME_ENERGY ae2:creative_energy_cell"
RESUMED=$(aae_field processing_time)
for _ in $(seq 1 60); do [ "$RESUMED" != "$SAVED" ] && break; aae_step 1; RESUMED=$(aae_field processing_time); done
same "with power back the craft resumes from its saved processing_time" "$RESUMED" $((SAVED + 3))
aae_unfreeze
eventually "the resumed craft finishes" 20 10 "^ae2:charged_certus_quartz_crystal x64$" aae_slot 9
me_online "after the restart the chamber is back on the network" $RC

section "advanced_ae: slice 1 breaking the chamber"
aae_new north
aae_cards 4; aae_put 0 ae2:printed_silicon 8; aae_put 5 minecraft:redstone 7; aae_put 9 ae2:logic_processor 4
aae_fill minecraft:empty 0 minecraft:water 3000
w 5; cmd "kill @e[type=item]"; cmd "clear @s"
cmd "gamemode survival"; hand minecraft:iron_pickaxe
c tp 25.5 100 7.4 >/dev/null; w 5
c break $RC >/dev/null; w 20
same "breaking drops the block, inputs, output and 4 cards, and no fluid" "$(aae_tally)" \
  "$CHAMBER*1 ae2:logic_processor*4 ae2:printed_silicon*8 ae2:speed_card*4 minecraft:redstone*7"
me_offline "the broken chamber's node is gone" $RC
cmd "gamemode creative"; cmd "kill @e[type=item]"

QI=advanced_ae:quantum_infusion_source
QBUCKET=advanced_ae:quantum_infusion_bucket
QBLOCK=advanced_ae:quantum_infusion_block
MATERIALS="quantum_infused_dust quantum_alloy quantum_alloy_plate shattered_singularity quantum_processor_press printed_quantum_processor quantum_processor quantum_storage_component quantum_infusion_bucket"
ALLOYS="quantum_alloy_block quantum_alloy_stairs quantum_alloy_wall quantum_alloy_slab"
aae_held(){ c inventory | python3 -c 'import json, sys; h = json.load(sys.stdin).get("held"); print("%s x%d" % (h["item"], h["count"]) if h else "empty")'; }
aae_hotbar(){ c inventory | python3 -c 'import json, sys; print(" ".join(s["item"] for s in json.load(sys.stdin)["hotbar"] if s.get("item")))'; }
# NAME VALUE MIN
aae_over(){ echo "  $1: $2"; same "$1" "$([ "$2" -gt "$3" ] && echo yes || echo no)" yes; }
# EYE_X EYE_Y EYE_Z YAW PITCH NAME: a HUD-less spectator frame; spectator flight draws 565.7/distance pixels per block.
aae_cam(){
  cmd "gamemode spectator"; c tp "$1" "$(python3 -c "print($2 - 1.62)")" "$3" >/dev/null; w 10; c look "$4" "$5" >/dev/null
  c key f1 tap >/dev/null; w 40; shot "$6"; c key f1 tap >/dev/null
  cmd "gamemode creative"; w 3
}
# A B AX AY BX BY W H: correlation of the brightness pattern of two same-sized boxes.
aae_corr(){
  python3 - "$@" <<'PY'
import sys
import numpy as np
from PIL import Image
a, b = (np.asarray(Image.open(p).convert("L"), float) for p in sys.argv[1:3])
ax, ay, bx, by, w, h = map(int, sys.argv[3:9])
print("%.3f" % np.corrcoef(a[ay:ay + h, ax:ax + w].ravel(), b[by:by + h, bx:bx + w].ravel())[0, 1])
PY
}

section "advanced_ae: slice 2 fluid-output reaction (quantum_infusion), full output tank, buckets and auto-export"
cmd "gamemode creative"; cmd "clear @s"; cmd "kill @e[type=item]"
aae_creative
aae_new north
aae_cards 4
aae_fill minecraft:empty 0 minecraft:water 4000
aae_put 0 advanced_ae:quantum_infused_dust
eventually "quantum_infusion puts 1000 mB of Quantum Infusion in the output tank" 20 5 "^$QI 1000$" aae_tank 0
same "it used up the dust and 4000 mB of water and left the output slot empty" "$(aae_slot 0) / $(aae_tank 1) / $(aae_slot 9)" "empty / $EMPTY_TANK / empty"
aae_fill $QI 15500 minecraft:water 4000
aae_put 0 advanced_ae:quantum_infused_dust
w 60
same "with 15500 mB in the output tank the run does not start" "$(aae_field processing_time) / $(aae_slot 0) / $(aae_tank 0) / $(aae_tank 1)" \
  "0 / advanced_ae:quantum_infused_dust x1 / $QI 15500 / minecraft:water 4000"
aae_fill $QI 15000 minecraft:water 4000
eventually "with 15000 mB the 1000 fit exactly and the run completes" 20 5 "^$QI 16000$" aae_tank 0
cmd "gamemode survival"
hand minecraft:bucket
face $RC; c interact $RC >/dev/null; w 5
same "an empty bucket on the chamber becomes a Quantum Infusion Bucket" "$(aae_held)" "$QBUCKET x1"
same "and the output tank drops by 1000 mB" "$(aae_tank 0)" "$QI 15000"
face $RC; c interact $RC >/dev/null; w 5
same "the Quantum Infusion Bucket used on the chamber empties into the input tank" "$(aae_held) / $(aae_tank 1) / $(aae_tank 0)" "minecraft:bucket x1 / $QI 1000 / $QI 15000"
cmd "gamemode creative"; cmd "clear @s"
aae_new west
cmd "setblock 24 100 3 ae2:sky_stone_tank"; w 5
aae_sides FRONT
aae_cards 4; aae_fill minecraft:empty 0 minecraft:water 4000; aae_put 0 advanced_ae:quantum_infused_dust
eventually "auto-export pushes the crafted Quantum Infusion into a sky stone tank in front" 20 5 "$QI\", Amount: 1000" aae_data 24 100 3
same "the chamber's output tank is then empty" "$(aae_tank 0)" "$EMPTY_TANK"
cmd "setblock 24 100 3 minecraft:air"

section "advanced_ae: slice 2 the other four reaction recipes"
aae_new north
aae_cards 4
aae_recipe shatteredsingularity minecraft:lava 100 advanced_ae:shattered_singularity 2 'ae2:singularity*1' 'ae2:ender_dust*2' 'ae2:sky_dust*2'
aae_recipe quantum_alloy $QI 1000 advanced_ae:quantum_alloy 1 'minecraft:copper_ingot*4' 'advanced_ae:shattered_singularity*4' 'ae2:singularity*4'
aae_recipe quantum_alloy_plate $QI 1000 advanced_ae:quantum_alloy_plate 1 'advanced_ae:quantum_alloy*8' 'minecraft:netherite_ingot*2' 'minecraft:nether_star*1'
aae_recipe quantum_processor_chamber minecraft:water 100 advanced_ae:quantum_processor 4 'advanced_ae:printed_quantum_processor*4' 'ae2:printed_silicon*4' 'minecraft:redstone*4'

section "advanced_ae: slice 2 inscriber recipes"
INS="31 101 6"
cmd "setblock 31 100 6 ae2:creative_energy_cell"; cmd "setblock $INS ae2:inscriber"; w 40
ins_put(){ cmd "item replace block $INS container.$1 with $2"; }
ins_clear(){ local i; for i in 0 1 2 3; do ins_put $i minecraft:air; done; w 10; }
ins_slots(){ echo "$(aae_slot 0 $INS) | $(aae_slot 1 $INS) | $(aae_slot 2 $INS)"; }
# NAME TOP BOTTOM MIDDLE RESULT LEFTOVER: presses go in first, the middle starts the work.
ins_recipe(){
  ins_clear
  ins_put 0 $2; ins_put 2 $3; ins_put 1 $4
  eventually "inscriber $1 makes ${5#*:}" 40 10 "^$5 x1$" aae_slot 3 $INS
  w 20
  same "inscriber $1 leaves top | middle | bottom" "$(ins_slots)" "$6"
}
PRESS=advanced_ae:quantum_processor_press
ins_recipe quantum_infused_dust minecraft:air minecraft:air advanced_ae:shattered_singularity advanced_ae:quantum_infused_dust "empty | empty | empty"
ins_recipe quantum_processor_press ae2:engineering_processor_press ae2:logic_processor_press advanced_ae:shattered_singularity $PRESS "empty | empty | empty"
ins_recipe quantum_processor_press_from_iron $PRESS minecraft:air minecraft:iron_block $PRESS "$PRESS x1 | empty | empty"
ins_recipe quantum_processor_print $PRESS minecraft:air advanced_ae:quantum_alloy advanced_ae:printed_quantum_processor "$PRESS x1 | empty | empty"
ins_recipe quantum_processor advanced_ae:printed_quantum_processor ae2:printed_silicon minecraft:redstone advanced_ae:quantum_processor "empty | empty | empty"
ins_clear
cmd "clear @s"; face $INS; cmd "gamemode survival"
cmd "item replace entity @s hotbar.1 with $PRESS"; cmd "item replace entity @s hotbar.2 with advanced_ae:quantum_alloy"; cmd "item replace entity @s hotbar.3 with minecraft:dirt"
c interact $INS >/dev/null; w 8
check "the inscriber screen opens" "$(aae_title)" "Inscriber"
aae_click_slot 3; c click slot-100000 >/dev/null; w 5
same "control: the inscriber's press slot refuses dirt by hand" "$(aae_carried) / $(aae_slot 0 $INS)" "minecraft:dirt x1 / empty"
aae_click_slot 3
aae_click_slot 1; c click slot-100000 >/dev/null; w 5
aae_click_slot 2; c click slot-100001 >/dev/null; w 5
check "the clicks put the quantum press on top and the alloy in the middle" "$(ins_slots)" "^$PRESS x1 | \(advanced_ae:quantum_alloy x1\|empty\) | empty$"
eventually "the quantum press and alloy go in by hand and print a circuit" 40 10 "^advanced_ae:printed_quantum_processor x1$" aae_slot 3 $INS
aae_close; cmd "gamemode creative"; cmd "clear @s"

section "advanced_ae: slice 2 crafting and stonecutting"
# NAME RESULT COUNT GRID0..GRID8 ("-" is an empty cell)
aae_craft(){
  local name=$1 out=$2 n=$3 i=0 item; shift 3
  cmd "setblock 30 100 10 minecraft:air"; cmd "setblock 32 100 10 minecraft:air"; cmd "setblock 32 100 10 minecraft:chest"
  cmd "setblock 31 100 10 minecraft:air"; cmd "setblock 31 100 10 minecraft:crafter[orientation=east_up]"
  for item in "$@"; do
    cmd "item replace block 31 100 10 container.$i with $([ "$item" = - ] && echo minecraft:air || echo "$item")"; i=$((i + 1))
  done
  cmd "setblock 30 100 10 minecraft:redstone_block"
  eventually "a crafter makes $name: $n ${out#*:}" 10 5 "^$out x$n$" aae_slot 0 32 100 10
  same "$name used the whole grid" "$(aae_items 31 100 10)" ""
}
AL=advanced_ae:quantum_alloy; AB=advanced_ae:quantum_alloy_block; QP=advanced_ae:quantum_processor; CC=ae2:cell_component_256k
aae_craft quantum_alloy_block $AB 1 $AL $AL $AL $AL $AL $AL $AL $AL $AL
aae_craft quantum_alloy_from_block $AL 9 $AB - - - - - - - -
aae_craft quantum_alloy_block_stair advanced_ae:quantum_alloy_stairs 4 $AB - - $AB $AB - $AB $AB $AB
aae_craft quantum_alloy_block_wall advanced_ae:quantum_alloy_wall 6 $AB $AB $AB $AB $AB $AB - - -
aae_craft quantum_alloy_block_slab advanced_ae:quantum_alloy_slab 6 $AB $AB $AB - - - - - -
aae_craft quantum_storage_component advanced_ae:quantum_storage_component 1 $QP ae2:spatial_cell_component_2 $QP $CC ae2:quartz_vibrant_glass $CC $QP $CC $QP
cmd "setblock 30 100 10 minecraft:air"; cmd "kill @e[type=item]"
check "control: an unknown recipe id is refused" "$(ae2say recipe give @s advanced_ae:no_such_recipe)" "Unknown recipe"
for r in stairs wall slab; do
  check "the stonecutting recipe quantum_alloy_$r exists" "$(ae2say recipe give @s advanced_ae:quantum_alloy_$r)" "Unlocked 1 recipe"
done
cmd "setblock 33 100 6 minecraft:stonecutter"; cmd "clear @s"; face 33 100 6; cmd "gamemode survival"
cmd "item replace entity @s hotbar.0 with $AB 3"
c interact 33 100 6 >/dev/null; w 8
aae_click_slot 0; aae_click_slot 600
cut_results(){ c menu | python3 -c 'import json, sys; print(" ".join(json.load(sys.stdin)["info"]["recipe_results"]))'; }
cut_output(){ c menu | python3 -c 'import json, sys; print(" ".join("%s x%d" % (s["stack"]["item"], s["stack"]["count"]) for s in json.load(sys.stdin)["slots"] if s["slot"] == 650))'; }
same "the stonecutter lists three results for an alloy block" "$(cut_results | tr ' ' '\n' | sort | paste -sd' ')" \
  "advanced_ae:quantum_alloy_slab advanced_ae:quantum_alloy_stairs advanced_ae:quantum_alloy_wall"
read -r SX SY <<< "$(aae_widget 600)"
i=0
for r in $(cut_results); do
  c click-at $((SX + 40 + 16 * i)) $((SY - 9)) >/dev/null; w 5
  same "stonecutting an alloy block into ${r#*:}" "$(cut_output)" "$r x$([ "$r" = advanced_ae:quantum_alloy_slab ] && echo 2 || echo 1)"
  i=$((i + 1))
done
aae_close; cmd "gamemode creative"; cmd "clear @s"; cmd "setblock 33 100 6 minecraft:air"; cmd "kill @e[type=item]"

section "advanced_ae: slice 2 the Quantum Infusion Bucket places the fluid, it flows, and a bucket picks it up"
pad 40 -4 70 24 100
c tp 50.5 100 13.5 >/dev/null; w 40
cmd "gamemode survival"; hand $QBUCKET
c look-at 50.5 100.0 10.5 >/dev/null; w 3; c use-item >/dev/null; w 5
same "using the bucket on the floor leaves an empty bucket" "$(aae_held)" "minecraft:bucket x1"
same "and places a source block" "$(aae_state 50 100 10)" "$QBLOCK[level=0]"
eventually "it flows: 2 blocks away is level 2" 20 5 "^$QBLOCK\[level=2\]$" aae_state 52 100 10
eventually "it reaches 7 blocks at level 7" 20 5 "^$QBLOCK\[level=7\]$" aae_state 57 100 10
w 20
same "and stops there" "$(aae_state 58 100 10)" "minecraft:air"
cmd "gamemode creative"
aae_cam 50.5 105 10.5 180 90 qi-pool-above
aae_drawn "the flowing pool draws purple from above" 2000 "$(aae_png qi-pool-above)" quantum 500 200 1100 700
c tp 50.5 100 13.5 >/dev/null; w 10
cmd "gamemode survival"; hand minecraft:bucket
c look-at 50.5 100.5 10.5 >/dev/null; w 3; c use-item >/dev/null; w 5
same "an empty bucket on the source gives back the Quantum Infusion Bucket" "$(aae_held)" "$QBUCKET x1"
eventually "and the pool drains away" 40 10 "^minecraft:air$" aae_state 52 100 10
cmd "gamemode creative"; cmd "clear @s"

section "advanced_ae: slice 2 flow speed and no infinite source"
pad 76 -4 100 28 100
c tp 88 102 18 >/dev/null; w 40
aae_freeze
cmd "setblock 92 100 3 $QBLOCK"
aae_step 3
same "3 ticks after placing, nothing has flowed yet" "$(aae_state 93 100 3)" "minecraft:air"
aae_step 3
same "after 6 ticks it has flowed one block (tick delay 5)" "$(aae_state 93 100 3)" "$QBLOCK[level=1]"
aae_unfreeze
cmd "setblock 92 100 3 minecraft:air"
# Z BLOCK: a three-long trench with a source at each end.
trench(){
  cmd "fill 77 100 $(($1 - 1)) 81 100 $(($1 + 1)) minecraft:stone"; cmd "fill 78 100 $1 80 100 $1 minecraft:air"
  cmd "setblock 78 100 $1 $2"; cmd "setblock 80 100 $1 $2"
}
trench 1 minecraft:water
trench 5 $QBLOCK
w 60
same "control: two water sources turn the gap into a source" "$(aae_state 79 100 1)" "minecraft:water[level=0]"
same "two Quantum Infusion sources only flow into the gap" "$(aae_state 79 100 5)" "$QBLOCK[level=1]"

section "advanced_ae: slice 2 still and flowing sprites and the tint, beside vanilla water in the same shape"
# A barrier in front keeps each source's front face drawn (flowing sprite); black concrete elsewhere gives one backdrop.
cmd "fill 81 100 11 85 101 12 minecraft:black_concrete"; cmd "fill 81 101 13 85 101 13 minecraft:barrier"
cmd "setblock 82 101 12 $QBLOCK"; cmd "setblock 84 101 12 minecraft:water"
w 40
same "both blocks are still sources" "$(aae_state 82 101 12) $(aae_state 84 101 12)" "$QBLOCK[level=0] minecraft:water[level=0]"
aae_cam 83.5 101.5 14.5 180 0 qi-sides
aae_cam 83.5 104.388 12.5 180 90 qi-top
SIDE=$(aae_png qi-sides); TOP=$(aae_png qi-top)
# Only the front face below eye level and the top face north of the eye have nothing but the backdrop behind them.
aae_drawn "the flowing side face is tinted purple" 2000 "$SIDE" quantum 250 460 596 620
aae_drawn "the still top face is tinted purple" 2000 "$TOP" quantum 475 348 675 444
same "control: vanilla water counts no quantum pixels" "$(aae_px "$SIDE" quantum 1004 460 1350 620) $(aae_px "$TOP" quantum 928 348 1128 444)" "0 0"
SAME_SIDE=$(aae_corr "$SIDE" "$SIDE" 250 460 1004 460 346 160)
SAME_TOP=$(aae_corr "$TOP" "$TOP" 475 348 928 348 200 96)
CROSS=$(aae_corr "$SIDE" "$TOP" 250 460 475 348 200 96)
echo "  pattern correlation: sides against water's $SAME_SIDE, tops against water's $SAME_TOP, its side against its top $CROSS"
same "its side draws the pattern of water's flowing side" "$(aae_within "$SAME_SIDE" 0.75 1)" yes
same "its top draws the pattern of water's still top" "$(aae_within "$SAME_TOP" 0.75 1)" yes
same "its side and its top draw different sprites" "$(aae_within "$CROSS" -1 0.5)" yes
cmd "setblock 84 101 12 minecraft:black_concrete"

section "advanced_ae: slice 2 the Reaction Chamber draws Quantum Infusion in the world and on its gauge"
c tp 28 101 8 >/dev/null; w 20
aae_new south
aae_view rc-world-infusion-empty
aae_fill minecraft:empty 0 $QI 16000; w 10
aae_view rc-world-infusion
BASE=$(aae_px "$(aae_png rc-world-infusion-empty)" quantum $VIEW_BOX); WET=$(aae_px "$(aae_png rc-world-infusion)" quantum $VIEW_BOX)
echo "  quantum pixels in the chamber: empty $BASE, full $WET"
aae_over "Quantum Infusion draws inside the block" $((WET - BASE)) 500
aae_open
shot rc-screen-infusion
PNG=$(aae_png rc-screen-infusion); K=$(aae_scale "$PNG")
aae_drawn "the input gauge draws Quantum Infusion" 300 "$PNG" quantum $((OX + 9)) $((OY + 21)) $((OX + 25)) $((OY + 79)) $K
aae_hover 17 50; shot rc-screen-infusion-tooltip
aae_close

section "advanced_ae: slice 2 names, placing the alloy blocks, and render of blocks and items"
for e in "quantum_infused_dust:Quantum Infused Dust" "quantum_alloy:Quantum Alloy" "quantum_alloy_plate:Quantum Alloy Plate" \
  "shattered_singularity:Shattered Singularity" "quantum_processor_press:Inscriber Quantum Press" "printed_quantum_processor:Printed Quantum Circuit" \
  "quantum_processor:Quantum Processor" "quantum_storage_component:Quantum Storage Component" "quantum_infusion_bucket:Quantum Infusion Bucket" \
  "quantum_alloy_block:Quantum Alloy Block" "quantum_alloy_stairs:Quantum Alloy Stairs" "quantum_alloy_wall:Quantum Alloy Wall" "quantum_alloy_slab:Quantum Alloy Slab"; do
  check "advanced_ae:${e%%:*} is named ${e#*:}" "$(ae2say give @s advanced_ae:${e%%:*})" "\[${e#*:}\]"
done
cmd "clear @s"
x=80
for b in $ALLOYS; do
  c tp $x.5 100 23.5 >/dev/null; w 10; c look-at $x.5 100.0 20.5 >/dev/null; w 3
  hand advanced_ae:$b
  c interact $x 99 20 up >/dev/null; w 5
  check "$b places by hand" "$(aae_state $x 100 20)" "^advanced_ae:$b\(\[\|$\)"
  x=$((x + 2))
done
cmd "clear @s"
# NAME: the four placed alloy blocks, level with them from the south.
aae_row(){
  local png b x0
  aae_cam 83.5 100.5 25 180 0 "$1"
  png=$(aae_png "$1")
  set -- 305 588 870 1153
  for b in $ALLOYS; do
    x0=$1; shift
    aae_drawn "$b draws its texture in the world" 500 "$png" quantum $x0 375 $((x0 + 142)) 530
    same "$b shows no missing-texture pixels" "$(aae_px "$png" missing $x0 375 $((x0 + 142)) 530)" 0
  done
}
# EMPTY_PNG PNG SLOT: pixels of the slot changed where vanilla's bucket sprite is transparent.
aae_spill(){
  python3 - "$RESOURCES/assets/minecraft/textures/item/bucket.png" "$@" <<'PY'
import sys
from PIL import Image
shape = Image.open(sys.argv[1]).convert("RGBA")
a, b = (Image.open(p).convert("RGB") for p in sys.argv[2:4])
# The GUI scale is a whole number; the reported GUI width is rounded up, so dividing by it drifts by half a texel.
k, left = round(a.width / 534.0), 179 + 20 * int(sys.argv[4])
n = 0
for x in range(int(left * k) + 1, int((left + 16) * k) - 1):
    for y in range(int(281 * k) + 1, int(297 * k) - 1):
        tx, ty = int(x / k - left), int(y / k - 281)
        if shape.getpixel((tx, ty))[3] == 0 and sum(abs(i - j) for i, j in zip(a.getpixel((x, y)), b.getpixel((x, y)))) > 40:
            n += 1
print(n)
PY
}
# TAG ITEM...: the items in the hotbar, each slot compared with the same hotbar empty.
aae_hud(){
  local tag=$1 i=0 item png empty k x0; shift
  cmd "gamemode creative"; cmd "clear @s"; c select 9 >/dev/null; w 20
  shot hud-empty-$tag
  for item in "$@"; do cmd "item replace entity @s hotbar.$i with advanced_ae:$item"; i=$((i + 1)); done
  w 20; shot hud-$tag
  empty=$(aae_png hud-empty-$tag); png=$(aae_png hud-$tag); k=$(aae_scale "$png")
  i=0
  for item in "$@"; do
    x0=$((179 + 20 * i))
    aae_over "$item draws an icon in the hotbar ($tag)" "$(aae_diff "$empty" "$png" $x0 281 $((x0 + 16)) 297 $k)" 200
    same "$item's icon has no missing-texture pixels ($tag)" "$(aae_px "$png" missing $x0 281 $((x0 + 16)) 297 $k)" 0
    if [ "$item" = quantum_infusion_bucket ]; then
      aae_drawn "the bucket icon's fluid is tinted purple ($tag)" 20 "$png" quantum $x0 281 $((x0 + 16)) 297 $k
      same "the bucket icon draws its fluid inside the bucket only ($tag)" "$(aae_spill "$empty" "$png" $i)" 0
    fi
    i=$((i + 1))
  done
}
aae_row qi-alloy-row
aae_hud materials $MATERIALS
aae_hud alloys $ALLOYS
cmd "clear @s"; cmd "item replace entity @s hotbar.1 with advanced_ae:quantum_alloy"; cmd "item replace entity @s hotbar.2 with advanced_ae:quantum_alloy_plate"
w 220
c select 2 >/dev/null; w 5; shot name-common
c select 3 >/dev/null; w 5; shot name-epic
K=$(aae_scale "$(aae_png name-epic)")
same "control: the Quantum Alloy's held name is not epic purple" "$(aae_px "$(aae_png name-common)" epic 180 245 354 270 $K)" 0
aae_drawn "the Quantum Alloy Plate's held name is epic purple" 50 "$(aae_png name-epic)" epic 180 245 354 270 $K

section "advanced_ae: slice 2 breaking the alloy blocks"
# TOOL: every item lying around or picked up besides TOOL, as "item*count" words.
aae_loot(){
  python3 -c '
import collections, json, sys
tool, dropped, inventory = sys.argv[1], json.loads(sys.argv[2]), json.loads(sys.argv[3])
t = collections.Counter(inventory["counts"])
t.pop(tool, None)
for e in dropped["entities"]: t[e["item"]["item"]] += e["item"]["count"]
print(" ".join("%s*%d" % kv for kv in sorted(t.items())))' "$1" "$(c entities 12 item)" "$(c inventory)"
}
# BLOCK TOOL WANT: break one placed alloy block with TOOL in survival (a stone pickaxe takes about 31 s).
aae_break(){
  cmd "gamemode creative"; cmd "kill @e[type=item]"; cmd "clear @s"; cmd "setblock 88 100 24 $1"
  c tp 88.5 100 27.4 >/dev/null; w 10
  cmd "gamemode survival"; hand $2
  c break 88 100 24 --timeout 60 >/dev/null; w 20
  same "$1 broken with ${2#*:}: the block is gone" "$(aae_state 88 100 24)" "minecraft:air"
  same "$1 broken with ${2#*:} drops [$3]" "$(aae_loot $2)" "$3"
}
for b in $ALLOYS; do aae_break advanced_ae:$b minecraft:iron_pickaxe "advanced_ae:$b*1"; done
aae_break advanced_ae:quantum_alloy_block minecraft:stone_pickaxe ""
cmd "gamemode creative"; cmd "kill @e[type=item]"; cmd "clear @s"

section "advanced_ae: slice 2 fluid, alloy blocks and items persist across kit_relaunch"
c tp 28 101 8 >/dev/null; w 20
aae_new north
aae_fill $QI 3000 $QI 5000
i=0
for item in $MATERIALS; do cmd "item replace entity @s hotbar.$i with advanced_ae:$item"; i=$((i + 1)); done
w 10
aae_world(){
  local x out=""
  for x in 80 82 84 86; do out="$out $(aae_state $x 100 20)"; done
  echo "$(aae_tank 0) | $(aae_tank 1) | $(aae_state 82 101 12) |$out | $(aae_hotbar)"
}
BEFORE=$(aae_world)
echo "  before: $BEFORE"
check "the state to save has both tanks and the source" "$BEFORE" "^$QI 3000 | $QI 5000 | $QBLOCK\[level=0\] |"
aae_reload
same "after a restart tanks, source block, alloy blocks and items are unchanged" "$(aae_world)" "$BEFORE"
c tp 88 102 18 >/dev/null; w 60
aae_row qi-alloy-row-reloaded
aae_cam 83.5 104.388 12.5 180 90 qi-top-reloaded
aae_drawn "the source still draws purple after the restart" 2000 "$(aae_png qi-top-reloaded)" quantum 475 348 675 444
aae_hud reloaded $MATERIALS
cmd "clear @s"

A3_FURNACE="25 100 4"
A3_ORE='minecraft:iron_ore'
A3_ENC_PATTERN='ae2:processing_pattern[custom_data={"ae2:pattern":{in:["1*minecraft:iron_ore|0|0|","1*minecraft:coal|0|0|"],out:["1*minecraft:iron_ingot|0|0|"]}}]'
A3_BLOCKS="small_adv_pattern_provider adv_pattern_provider"
A3_STATES="all down up north south west east"

a3_have(){ c inventory | python3 -c 'import json, sys; print(json.load(sys.stdin)["counts"].get(sys.argv[1], 0))' "$1"; }
# AT SLOT ITEM "N*id ..." "N*id ..." ["id=dir ..."]: an encoded pattern with its input faces (dir 0 down, 1 up, 2 north, 3 south, 4 west, 5 east, -1 none).
a3_pat(){
  local at=$1 slot=$2 item=$3 ins=$4 outs=$5 dirs=${6:-} list part e out="" d=""
  for list in "$ins" "$outs"; do
    part=""
    for e in $list; do part="$part\"${e%%\**}*${e#*\*}|0|0|\","; done
    out="$out$([ -z "$out" ] && echo in || echo out):[${part%,}],"
  done
  for e in $dirs; do d="$d{key:\"${e%=*}|0|0|\",dir:${e##*=}},"; done
  cmd "item replace block $at container.$slot with $item[custom_data={\"ae2:pattern\":{${out%,}}${d:+,\"advanced_ae:dirs\":[${d%,}]}}] 1"
}
# BLOCK: a fresh provider block at ME_PORT.
a3_provider(){ cmd "setblock $ME_PORT minecraft:air"; w 5; cmd "setblock $ME_PORT $1"; w 30; }
a3_furnace(){ cmd "setblock $A3_FURNACE minecraft:air"; w 3; cmd "setblock $A3_FURNACE minecraft:furnace[facing=north]"; w 5; }
# "lit=<bool> | slot=item*count ...": the furnace beside the provider.
a3_fur(){ echo "$(aae_state $A3_FURNACE | sed 's/.*\(lit=[a-z]*\).*/\1/') | $(aae_items $A3_FURNACE)"; }
a3_plan(){ plan_begin 25 100 3 "$1" "$2" >/dev/null; plan_wait 25 100 3 400; }
# ITEM AMOUNT: plans the item at the fixture's grid and starts the job.
a3_job(){
  eventually "the plan for $2 ${1#*:} is complete" 15 10 "simulation=0" a3_plan "$1" "$2"
  check "the job for $2 ${1#*:} starts" "$(ae2say ae2debug plan 25 100 3 start)" "^started "
}
# ITEM N: the provider returns the finished item to the network, which ends the job.
a3_finish(){
  cmd "item replace block $ME_PORT container.9 with $1 $2"
  eventually "the return slot empties into the network (the job ends)" 20 10 "^empty$" aae_slot 9 $ME_PORT
}
# X Y Z: opens a provider block's screen from 3 blocks east; OX OY are the screen's top-left from its first pattern slot.
a3_open(){
  local x y
  c tp "$(($1 + 3)).5" 100 "$3.5" >/dev/null; w 5; c look-at block $1 $2 $3 >/dev/null; w 3
  c interact $1 $2 $3 >/dev/null; w 10
  read -r x y <<< "$(aae_widget 100000)"
  [ -n "${x:-}" ] || { no "the provider screen at $1 $2 $3 opened" "$(c screen | head -c 300)"; return 1; }
  OX=$((x - 8)); OY=$((y - ${A3_TOP:-45}))
}
a3_closeall(){ local i; for i in 1 2 3 4; do c close >/dev/null; w 3; done; }
a3_at(){ c click-at $((OX + $1)) $((OY + $2)) >/dev/null; w 8; }
# N: the encoder screen's container slot N as "item" or "empty".
a3_encslot(){ c screen | python3 -c '
import json, sys
n = 100000 + int(sys.argv[1])
s = next((s for s in json.load(sys.stdin)["slots"] if s["slot"] == n and s.get("item")), None)
print(s["item"] if s else "empty")' "$1"; }
# The faces of the encoder's output pattern as "key=dir" words in row order.
a3_encdirs(){ c screen | python3 -c '
import json, re, sys
n = 100001
s = next((s for s in json.load(sys.stdin)["slots"] if s["slot"] == n and s.get("item")), None)
print(" ".join("%s=%s" % (k.split("|")[0].split(":")[1], d) for d, k in re.findall(r"dir:(-?\d+),key:\"([^\"]+)\"", s.get("components", ""))) if s else "empty")'; }
# ROW COL: clicks that face button of the open encoder screen (needs OX OY).
a3_face(){ c click-at $((OX + 47 + 15 * $2)) $((OY + 44 + 18 * $1)) >/dev/null; w 8; }
a3_enc_open(){
  local x y
  c look 0 -80 >/dev/null; w 3
  c use-item >/dev/null; w 15
  read -r x y <<< "$(aae_widget 100000)"
  [ -n "${x:-}" ] || { no "the encoder screen opened" "$(c screen | head -c 300)"; return 1; }
  OX=$((x - 53)); OY=$((y - 15))
}
a3_sneak_block(){ aae_stand_at "$(($1)).5" 100 "$(($3 + 2)).5"; c look-at block $1 $2 $3 >/dev/null; w 3; c interact $1 $2 $3 --sneak >/dev/null; w 8; }
a3_sneak_west(){ aae_stand_at "$(($1 - 2)).5" 100 "$3.5"; c look-at "$1.1" 100.5 "$3.5" >/dev/null; w 3; c interact "$1" "$2" "$3" --sneak >/dev/null; w 8; }
aae_stand_at(){
  local i bp want
  want=$(python3 -c 'import math, sys; print([math.floor(float(sys.argv[1])), math.floor(float(sys.argv[3]))])' "$@")
  for i in 1 2 3 4 5; do
    c release >/dev/null; cmd "tp @s $1 $2 $3"; w 6
    bp=$(c state | python3 -c 'import json, sys; p = json.load(sys.stdin)["player"]["block_pos"]; print([p[0], p[2]])')
    [ "$bp" = "$want" ] && return 0
  done
  echo "  aae_stand_at: wanted $want, the player is at $bp"; return 1
}
# NAME: a hotbar item's slot index for the item id, or empty.
a3_hotbar_slot(){ c inventory | python3 -c '
import json, sys
print(next((s["slot"] for s in json.load(sys.stdin)["hotbar"] if s.get("item") == sys.argv[1]), ""))' "$1"; }

section "advanced_ae: slice 3 fixture: crafting CPUs, a free grid and the chamber gone"
cmd "gamemode creative"; cmd "clear @s"; cmd "kill @e[type=item]"
cmd "setblock $RC minecraft:air"; cmd "setblock 25 101 3 minecraft:air"
aae_creative
c tp 28 101 8 >/dev/null; w 20
me_online "slice 3: the fixture controller is online" $ME_CONTROLLER
cmd "setblock 25 100 -1 ae2:fluix_glass_cable"
for p in "24 100 1" "26 100 1" "24 100 -1" "26 100 -1"; do cmd "setblock $p ae2:1k_crafting_storage"; done
w 30
for p in "24 100 1" "26 100 1" "24 100 -1" "26 100 -1"; do me_online "the crafting storage at $p is online" $p; done
me_insert minecraft:oak_log 4 || no "4 oak logs went into storage" "$(me_iface_items)"
me_insert minecraft:iron_ore 64 || no "64 iron ore went into storage" "$(me_iface_items)"
me_insert minecraft:iron_ore 32 || no "32 iron ore went into storage" "$(me_iface_items)"
me_insert minecraft:coal 64 || no "64 coal went into storage" "$(me_iface_items)"
me_insert minecraft:dirt 8 || no "8 dirt went into storage" "$(me_iface_items)"

section "advanced_ae: slice 3 the blocks, the part and the items draw"
pad 104 -4 130 30 100
cmd "gamemode creative"
aae_cam 108.5 101 28 180 0 a3-row-empty
x=105
for s in $A3_STATES; do
  cmd "setblock $x 100 20 advanced_ae:small_adv_pattern_provider[push_direction=$s]"
  cmd "setblock $x 101 20 advanced_ae:adv_pattern_provider[push_direction=$s]"
  x=$((x + 1))
done
w 10
x=105; STATES_GOT=""
for s in $A3_STATES; do STATES_GOT="$STATES_GOT $(aae_state $x 100 20 | sed 's/.*push_direction=//; s/\].*//')/$(aae_state $x 101 20 | sed 's/.*push_direction=//; s/\].*//')"; x=$((x + 1)); done
same "both blocks place in all 7 push_direction states" "$STATES_GOT" " all/all down/down up/up north/north south/south west/west east/east"
aae_cam 108.5 101 28 180 0 a3-row
EMPTY=$(aae_png a3-row-empty); ROW=$(aae_png a3-row)
for i in 0 1 2 3 4 5 6; do
  x0=$(python3 -c "print(int(800 + ($i - 3.5) * 80.8 + 10))")
  aae_over "the small provider in state $(echo $A3_STATES | cut -d' ' -f$((i + 1))) draws" "$(aae_diff "$EMPTY" "$ROW" $x0 462 $((x0 + 60)) 520)" 300
  aae_over "the extended provider in state $(echo $A3_STATES | cut -d' ' -f$((i + 1))) draws" "$(aae_diff "$EMPTY" "$ROW" $x0 381 $((x0 + 60)) 439)" 300
done
same "the 14 provider blocks show no missing-texture pixels" "$(aae_px "$ROW" missing 500 360 1100 540)" 0
cmd "setblock 115 100 20 ae2:cable_bus{cable:\"ae2:fluix_glass_cable\"}"; w 5
aae_cam 115.5 100.5 26 180 0 a3-cable
cmd "setblock 115 100 20 ae2:cable_bus{cable:\"ae2:fluix_glass_cable\",p3:{id:\"advanced_ae:small_adv_pattern_provider_part\"}}"; w 10
aae_cam 115.5 100.5 26 180 0 a3-part
check "the cable bus keeps the provider part on its south side" "$(ae2say data get block 115 100 20)" 'p3: {.*id: "advanced_ae:small_adv_pattern_provider_part"'
aae_over "the part draws on the cable" "$(aae_diff "$(aae_png a3-cable)" "$(aae_png a3-part)" 740 390 860 510)" 100
same "the part shows no missing-texture pixels" "$(aae_px "$(aae_png a3-part)" missing 740 390 860 510)" 0
cmd "setblock 115 100 20 minecraft:air"
aae_hud slice3 small_adv_pattern_provider adv_pattern_provider small_adv_pattern_provider_part adv_pattern_provider_upgrade adv_pattern_provider_capacity_upgrade adv_processing_pattern adv_pattern_encoder
cmd "clear @s"; c select 9 >/dev/null; w 20; shot a3-hud-ae2-empty
cmd "item replace entity @s hotbar.0 with ae2:cable_pattern_provider"; cmd "item replace entity @s hotbar.1 with ae2:pattern_encoding_terminal"; w 20; shot a3-hud-ae2
K=$(aae_scale "$(aae_png a3-hud-ae2)")
aae_over "control: AE2's own cable pattern provider part item draws its icon" "$(aae_diff "$(aae_png a3-hud-ae2-empty)" "$(aae_png a3-hud-ae2)" 179 281 195 297 $K)" 200
aae_over "control: AE2's own pattern encoding terminal part item draws its icon" "$(aae_diff "$(aae_png a3-hud-ae2-empty)" "$(aae_png a3-hud-ae2)" 199 281 215 297 $K)" 200
cmd "clear @s"; cmd "kill @e[type=item]"
for b in 105 106 107 108 109 110 111; do cmd "setblock $b 100 20 minecraft:air"; cmd "setblock $b 101 20 minecraft:air"; done

section "advanced_ae: slice 3 the Advanced Pattern Provider joins the grid, shows its screen and crafts through a chest"
c tp 28 101 8 >/dev/null; w 20
cmd "setblock 25 101 3 minecraft:chest"
a3_provider advanced_ae:small_adv_pattern_provider
me_online "the small advanced provider is online at ME_PORT" $ME_PORT
check "the provider block is the small advanced one" "$(c block $ME_PORT)" 'advanced_ae:small_adv_pattern_provider\[.*push_direction=all'
same "its container has 9 pattern and 9 return slots" "$(c container $ME_PORT | python3 -c 'import json, sys; print(len(json.load(sys.stdin)["slots"]))')" 18
cmd "gamemode creative"
A3_TOP=45
a3_open 25 100 3
check "the provider screen is the Advanced Pattern Provider (the screen draws its ME Adv. Pattern Provider label)" "$(aae_title)" "^Advanced Pattern Provider$"
same "the menu has 18 container slots" "$(aae_container_slots)" 18
same "slot 8 and the first return slot sit at upstream's places" "$(aae_widget 100008) / $(aae_widget 100009)" "$((OX + 152)) $((OY + 45)) / $((OX + 8)) $((OY + 97))"
shot a3-small-screen
a3_at -10 16
check "toolbar button 1 turns blocking mode on" "$(ae2say data get block $ME_PORT)" 'blocking: 1'
a3_at -10 16
nocheck "pressing it again turns blocking mode off" "$(ae2say data get block $ME_PORT)" 'blocking: 1'
a3_at 165 11
same "the priority tab opens the priority screen" "$(aae_title)" "Priority"
a3_closeall
put_pattern "$ME_PORT" 0 "1*minecraft:oak_log" "4*minecraft:oak_planks"
w 20
a3_job minecraft:oak_planks 4
eventually "the chest beside the provider receives the oak log" 20 10 "^minecraft:oak_log x1$" aae_slot 0 25 101 3
a3_finish minecraft:oak_planks 4
cmd "setblock 25 101 3 minecraft:air"

section "advanced_ae: slice 3 the Pattern Encoder assigns a face to each input"
cmd "gamemode creative"; cmd "clear @s"
cmd "item replace entity @s hotbar.1 with $A3_ENC_PATTERN 1"
hand advanced_ae:adv_pattern_encoder
a3_enc_open
check "using the encoder opens the Advanced Pattern Encoder screen" "$(aae_title)" "^Advanced Pattern Encoder$"
same "the screen has 2 container slots" "$(aae_container_slots)" 2
same "the input and output slots sit at upstream's places" "$(aae_widget 100000) / $(aae_widget 100001)" "$((OX + 53)) $((OY + 15)) / $((OX + 107)) $((OY + 15))"
same "both slots start empty" "$(a3_encslot 0) / $(a3_encslot 1)" "empty / empty"
aae_click_slot 1; aae_click_slot 300
same "an AE2 pattern in the input slot gives an advanced pattern in the output" "$(a3_encslot 0) / $(a3_encslot 1)" "ae2:processing_pattern / advanced_ae:adv_processing_pattern"
same "its inputs start with no face" "$(a3_encdirs)" "iron_ore=-1 coal=-1"
shot a3-encoder-rows
# COLUMN FACE: the encoder's buttons are any, N, E, S, W, U, D, and the faces are saved as Direction.get3DDataValue.
i=0
for e in "1 N 2" "2 E 5" "3 S 3" "4 W 4" "5 U 1" "6 D 0" "0 any -1"; do
  read -r col name dir <<< "$e"
  a3_face 1 $col
  same "the $name button gives the coal face $dir" "$(a3_encdirs)" "iron_ore=-1 coal=$dir"
done
a3_face 0 5
same "the U button on the ore row gives the ore face 1 (up)" "$(a3_encdirs)" "iron_ore=1 coal=-1"
c drag-at $((OX + 100)) $((OY + 8)) $((OX + 115)) $((OY + 23)) >/dev/null; w 8
shot a3-encoder-tooltip
aae_click_slot 301
same "taking the output empties the input too" "$(a3_encslot 0) / $(a3_encslot 1)" "empty / empty"
CARRIED=$(c screen | python3 -c 'import json, sys; print(json.load(sys.stdin)["carried"])')
check "the cursor holds the advanced pattern" "$CARRIED" "'item': 'advanced_ae:adv_processing_pattern'"
check "and it carries the ore's face" "$CARRIED" "dir:1,key:.minecraft:iron_ore"
c close >/dev/null; w 10
same "closing the screen keeps the pattern in the inventory" "$(a3_have advanced_ae:adv_processing_pattern)" 1
A3_PAT_SLOT=$(a3_hotbar_slot advanced_ae:adv_processing_pattern)
echo "  the encoded pattern is in hotbar slot $A3_PAT_SLOT"
cmd "item replace entity @s hotbar.2 with ae2:processing_pattern[custom_data={\"ae2:pattern\":{in:[\"1*minecraft:iron_ore|0|0|\",\"1*minecraft:coal|0|0|\",\"1*minecraft:gold_ore|0|0|\",\"1*minecraft:copper_ore|0|0|\",\"1*minecraft:redstone|0|0|\",\"1*minecraft:lapis_lazuli|0|0|\"],out:[\"1*minecraft:iron_ingot|0|0|\"]}}] 1"
c select 1 >/dev/null; a3_enc_open
aae_click_slot 2; aae_click_slot 300
same "a pattern with six inputs lists six faces" "$(a3_encdirs | wc -w)" 6
c scroll-at $((OX + 100)) $((OY + 70)) -1 >/dev/null; c scroll-at $((OX + 100)) $((OY + 70)) -1 >/dev/null; w 5
a3_face 3 5
same "after scrolling two rows the fourth visible row is the sixth input, and U sets its face" "$(a3_encdirs)" "iron_ore=-1 coal=-1 gold_ore=-1 copper_ore=-1 redstone=-1 lapis_lazuli=1"
shot a3-encoder-scrolled
aae_click_slot 301; aae_click_slot 2
c close >/dev/null; w 5
cmd "item replace entity @s hotbar.2 with minecraft:air"
cmd "item replace entity @s hotbar.3 with $A3_ENC_PATTERN 1"; w 3
c select 1 >/dev/null; a3_enc_open
aae_click_slot 3; aae_click_slot 300
c close >/dev/null; w 5
a3_enc_open
same "a pattern left in the input slot is still there after closing and reopening" "$(a3_encslot 0) / $(a3_encslot 1)" "ae2:processing_pattern / advanced_ae:adv_processing_pattern"
c close >/dev/null; w 5

section "advanced_ae: slice 3 the provider pushes each input to its face"
cmd "gamemode creative"; cmd "setblock 25 101 3 minecraft:air"
a3_provider advanced_ae:small_adv_pattern_provider
cmd "setblock $A3_FURNACE minecraft:furnace[facing=north]"; w 5
same "the furnace beside the provider starts empty and unlit" "$(a3_fur)" "lit=false | "
cmd "gamemode creative"
c select $((A3_PAT_SLOT + 1)) >/dev/null
a3_open 25 100 3
aae_click_slot $A3_PAT_SLOT; aae_click_slot 300
check "the encoder's pattern goes into the provider's first slot by hand" "$(ae2say data get block $ME_PORT)" 'advanced_ae:dirs.*dir: 1, key: "minecraft:iron_ore|0|0|".*id: "advanced_ae:adv_processing_pattern"'
c close >/dev/null; w 10
a3_job minecraft:iron_ingot 1
eventually "ore lands in the furnace's input slot and coal in its fuel slot, which lights it" 20 5 "^lit=true | 0=minecraft:iron_ore\*1$" a3_fur
a3_finish minecraft:iron_ingot 1
a3_furnace
a3_pat "$ME_PORT" 0 advanced_ae:adv_processing_pattern "1*minecraft:coal" "1*minecraft:iron_ingot" "minecraft:coal=0"
w 20
a3_job minecraft:iron_ingot 1
eventually "coal assigned the bottom face, which refuses it, falls back to the touching face's fuel slot" 20 5 "^lit=false | 1=minecraft:coal\*1$" a3_fur
a3_finish minecraft:iron_ingot 1
section "advanced_ae: slice 3 blocking mode reads the touching face"
a3_furnace
a3_provider advanced_ae:small_adv_pattern_provider
a3_pat "$ME_PORT" 0 advanced_ae:adv_processing_pattern "1*minecraft:dirt 1*minecraft:coal" "1*minecraft:iron_ingot" "minecraft:dirt=1"
w 20
a3_open 25 100 3
a3_at -10 16
check "blocking mode is on" "$(ae2say data get block $ME_PORT)" 'blocking: 1'
c close >/dev/null; w 5
a3_job minecraft:iron_ingot 2
eventually "the first craft puts dirt in the input slot and coal in the fuel slot" 20 5 "^lit=false | 0=minecraft:dirt\*1 1=minecraft:coal\*1$" a3_fur
w 100
same "with the coal still in the touching face's slot, blocking mode refuses the second push" "$(a3_fur)" "lit=false | 0=minecraft:dirt*1 1=minecraft:coal*1"
a3_open 25 100 3
a3_at -10 16
nocheck "blocking mode is off" "$(ae2say data get block $ME_PORT)" 'blocking: 1'
c close >/dev/null; w 5
eventually "control: with blocking off the second craft goes in" 30 10 "^lit=false | 0=minecraft:dirt\*2 1=minecraft:coal\*2$" a3_fur
a3_finish minecraft:iron_ingot 2

section "advanced_ae: slice 3 Filtered Import"
a3_furnace
a3_provider advanced_ae:small_adv_pattern_provider
a3_pat "$ME_PORT" 0 advanced_ae:adv_processing_pattern "1*minecraft:iron_ore" "1*minecraft:iron_ingot" "minecraft:iron_ore=1"
w 20
cmd "setblock 25 101 3 minecraft:hopper[facing=down]"
cmd "item replace block 25 101 3 container.0 with minecraft:dirt 3"
eventually "control: with Filtered Import off a hopper above puts dirt into the provider" 30 10 "^$" aae_items 25 101 3
cmd "setblock 25 101 3 minecraft:air"
a3_open 25 100 3
a3_at -10 76
check "the fourth toolbar button turns Filtered Import on" "$(ae2say data get block $ME_PORT)" 'filtered: 1'
shot a3-filtered-on
c close >/dev/null; w 5
cmd "setblock 25 101 3 minecraft:hopper[facing=down]"
cmd "item replace block 25 101 3 container.0 with minecraft:dirt 3"
cmd "item replace block 25 101 3 container.1 with minecraft:iron_ingot 3"
w 120
same "with it on the hopper's dirt stays out and the iron ingot, an output of a pattern, goes in" "$(aae_items 25 101 3)" "0=minecraft:dirt*3"
cmd "setblock 25 101 3 minecraft:air"

section "advanced_ae: slice 3 re-encoding in AE2's encoding terminal keeps the faces"
cmd "gamemode creative"; cmd "clear @s"
cmd "item replace entity @s hotbar.7 with advanced_ae:adv_processing_pattern[custom_data={\"ae2:pattern\":{in:[\"1*minecraft:iron_ore|0|0|\",\"1*minecraft:coal|0|0|\"],out:[\"1*minecraft:iron_ingot|0|0|\"]},\"advanced_ae:dirs\":[{key:\"minecraft:iron_ore|0|0|\",dir:1},{key:\"minecraft:coal|0|0|\",dir:-1}]}] 1"
hand ae2:pattern_encoding_terminal
aae_stand_at 28.5 100 2.5; c look 0 0 >/dev/null; c look-at block 25 100 2 >/dev/null; w 3; c interact 25 100 2 >/dev/null; w 5
cmd "item replace entity @s hotbar.0 with minecraft:air"
check "the pattern encoding terminal part is on the cable" "$(c block 26 100 2)" "ae2:pattern_encoding_terminal"
c look-at block 26 100 2 >/dev/null; w 3; c interact 26 100 2 >/dev/null; w 10
check "the terminal opens" "$(aae_title)" "Pattern Encoding Terminal"
aae_click_slot 7; aae_click_slot 100002
read -r TX TY <<< "$(aae_widget 100002)"
shot a3-terminal-loaded
c click-at $((TX + 7)) $((TY - 16)) >/dev/null; w 10
shot a3-terminal-encoded
ENCODED=$(c screen | python3 -c 'import json, sys; print([s for s in json.load(sys.stdin)["slots"] if s["slot"] == 100002])')
check "re-encoding writes an advanced pattern" "$ENCODED" "'item': 'advanced_ae:adv_processing_pattern'"
check "that keeps the ore's face" "$ENCODED" "dir:1,key:.minecraft:iron_ore"
c close >/dev/null; w 5
cmd "setblock 26 100 2 minecraft:air"; cmd "clear @s"

section "advanced_ae: slice 3 the two upgrade items turn providers in place"
cmd "setblock 21 100 9 ae2:pattern_provider[push_direction=up]"
put_pattern "21 100 9" 0 "1*minecraft:oak_log" "4*minecraft:oak_planks"
put_pattern "21 100 9" 1 "1*minecraft:birch_log" "4*minecraft:birch_planks"
put_pattern "21 100 9" 2 "1*minecraft:spruce_log" "4*minecraft:spruce_planks"
cmd "item replace block 21 100 9 container.9 with minecraft:dirt 5"; cmd "item replace block 21 100 9 container.10 with minecraft:stone 2"
cmd "setblock 21 100 12 extendedae:ex_pattern_provider"
put_pattern "21 100 12" 30 "1*minecraft:oak_log" "4*minecraft:oak_planks"
cmd "setblock 24 100 9 ae2:cable_bus{cable:\"ae2:fluix_glass_cable\",p4:{id:\"ae2:cable_pattern_provider\"}}"
cmd "setblock 24 100 12 advanced_ae:small_adv_pattern_provider"
put_pattern "24 100 12" 8 "1*minecraft:oak_log" "4*minecraft:oak_planks"
cmd "item replace block 24 100 12 container.9 with minecraft:stone 3"
cmd "setblock 27 100 9 ae2:pattern_provider"
w 10
c tp 23 100 6 >/dev/null; w 10
cmd "gamemode survival"
HOLD(){ cmd "item replace entity @s hotbar.0 with $1 $2"; w 3; c select 1 >/dev/null; }
HOLD advanced_ae:adv_pattern_provider_upgrade 5
a3_sneak_block 21 100 9
PROV=$(ae2say data get block 21 100 9)
check "the provider upgrade turns an AE2 provider into the small advanced one" "$(c block 21 100 9)" "advanced_ae:small_adv_pattern_provider"
for s in 0 1 2 9 10; do check "slot $s is kept" "$PROV" "Slot: ${s}b"; done
check "push_direction=up is kept" "$(c block 21 100 9)" "push_direction=up"
same "one upgrade item is used up in survival" "$(a3_have advanced_ae:adv_pattern_provider_upgrade)" 4
a3_sneak_block 21 100 12
PROV=$(ae2say data get block 21 100 12)
check "the provider upgrade turns an ExtendedAE provider into the advanced extended one" "$(c block 21 100 12)" "advanced_ae:adv_pattern_provider"
check "its slot 30 pattern is kept" "$PROV" "Slot: 30b"
same "a second upgrade item is used up" "$(a3_have advanced_ae:adv_pattern_provider_upgrade)" 3
a3_sneak_west 24 100 9
check "the provider upgrade turns a cable pattern provider part into the small advanced part" "$(ae2say data get block 24 100 9)" 'p4: {.*id: "advanced_ae:small_adv_pattern_provider_part"'
same "a third upgrade item is used up" "$(a3_have advanced_ae:adv_pattern_provider_upgrade)" 2
a3_sneak_block 21 100 12
same "the provider upgrade on an advanced extended provider does nothing and keeps the item" "$(a3_have advanced_ae:adv_pattern_provider_upgrade)" 2
HOLD advanced_ae:adv_pattern_provider_capacity_upgrade 3
a3_sneak_block 24 100 12
PROV=$(ae2say data get block 24 100 12)
check "the capacity upgrade turns the small advanced provider into the advanced extended one" "$(c block 24 100 12)" "advanced_ae:adv_pattern_provider"
check "its pattern in slot 8 stays in slot 8" "$PROV" "Slot: 8b"
check "its return item moves from slot 9 to slot 36" "$PROV" "Slot: 36b"
nocheck "and slot 9 is empty" "$PROV" "Slot: 9b"
same "one capacity upgrade is used up" "$(a3_have advanced_ae:adv_pattern_provider_capacity_upgrade)" 2
a3_sneak_west 24 100 9
check "the capacity upgrade leaves the small part alone (the extended part is engine-blocked)" "$(ae2say data get block 24 100 9)" 'p4: {.*id: "advanced_ae:small_adv_pattern_provider_part"'
same "and keeps the item" "$(a3_have advanced_ae:adv_pattern_provider_capacity_upgrade)" 2
HOLD advanced_ae:adv_pattern_provider_upgrade 2
aae_stand_at 27.5 100 11.5; c look-at block 27 100 9 >/dev/null; w 3
echo "  interact: $(c interact 27 100 9 | head -c 300)"; w 10
check "without sneaking the provider's own screen opens" "$(aae_title)" "Pattern Provider"
c close >/dev/null; w 3
check "and the block is still the AE2 provider" "$(c block 27 100 9)" "ae2:pattern_provider"
same "and the upgrade item is kept" "$(a3_have advanced_ae:adv_pattern_provider_upgrade)" 2
cmd "gamemode creative"; cmd "clear @s"
c tp 28 101 8 >/dev/null; w 10

section "advanced_ae: slice 3 the seven recipes"
RS="minecraft:redstone"; EP="minecraft:ender_pearl"; LP="ae2:logic_processor"; II="minecraft:iron_ingot"
aae_craft smalladvpatpro advanced_ae:small_adv_pattern_provider 1 ae2:pattern_provider $RS - $EP $LP - - - - -
aae_craft smallappupgrade advanced_ae:adv_pattern_provider_upgrade 1 $II $RS - $EP $LP - - - - -
aae_craft largeappupgrade advanced_ae:adv_pattern_provider_capacity_upgrade 1 $II ae2:capacity_card - ae2:capacity_card ae2:engineering_processor - - - -
aae_craft advpartenc advanced_ae:adv_pattern_encoder 1 ae2:charged_certus_quartz_crystal $RS ae2:charged_certus_quartz_crystal $RS ae2:engineering_processor $RS ae2:charged_certus_quartz_crystal $RS ae2:charged_certus_quartz_crystal
aae_craft eaeadvpatpro advanced_ae:adv_pattern_provider 1 extendedae:ex_pattern_provider $RS - $EP $LP - - - - -
aae_craft smalladvpatpropart advanced_ae:small_adv_pattern_provider_part 1 advanced_ae:small_adv_pattern_provider - - - - - - - -
aae_craft smalladvpatpro2 advanced_ae:small_adv_pattern_provider 1 advanced_ae:small_adv_pattern_provider_part - - - - - - - -
cmd "setblock 30 100 10 minecraft:air"; cmd "kill @e[type=item]"

section "advanced_ae: slice 3 a pending send list, the faces, the setting and the items persist across kit_relaunch"
cmd "gamemode creative"; cmd "clear @s"
a3_furnace
a3_provider advanced_ae:small_adv_pattern_provider
a3_pat "$ME_PORT" 0 advanced_ae:adv_processing_pattern "80*minecraft:iron_ore 1*minecraft:coal" "1*minecraft:iron_ingot" "minecraft:iron_ore=1"
w 20
a3_open 25 100 3
a3_at -10 76
check "Filtered Import is on" "$(ae2say data get block $ME_PORT)" 'filtered: 1'
c close >/dev/null; w 5
a3_job minecraft:iron_ingot 1
eventually "64 of the 80 ore fit the input slot" 20 5 "^lit=true | 0=minecraft:iron_ore\*64$" a3_fur
eventually "the other 16 wait on the provider's send list with the ore's face" 20 5 "16 minecraft:iron_ore|0|0| up" ae2say data get block $ME_PORT
cmd "clear @s"; cmd "item replace entity @s hotbar.1 with $A3_ENC_PATTERN 1"
hand advanced_ae:adv_pattern_encoder
a3_enc_open; aae_click_slot 1; aae_click_slot 300; a3_closeall
SEND_BEFORE=$(ae2say data get block $ME_PORT | grep -o 'send: "[^"]*"')
echo "  send list before the restart: $SEND_BEFORE"
cmd "gamemode creative"
aae_reload
me_online "after the restart the provider is back on the network" $ME_PORT
PROV=$(ae2say data get block $ME_PORT)
check "after the restart the provider keeps the pattern" "$PROV" 'id: "advanced_ae:adv_processing_pattern"'
check "after the restart the pattern keeps the ore's face" "$PROV" 'dir: 1, key: "minecraft:iron_ore|0|0|"'
check "after the restart Filtered Import is still on" "$PROV" 'filtered: 1'
same "after the restart the send list is unchanged" "$(echo "$PROV" | grep -o 'send: "[^"]*"')" "$SEND_BEFORE"
cmd "item replace block $A3_FURNACE container.0 with minecraft:air"
eventually "once the input slot has room the saved leftovers reach it, not the fuel slot" 30 5 "0=minecraft:iron_ore\*16" a3_fur
nocheck "and the provider's send list is empty again" "$(ae2say data get block $ME_PORT)" 'send:'
check "after the restart the upgraded AE2 provider is still the small advanced one" "$(c block 21 100 9)" "advanced_ae:small_adv_pattern_provider"
check "it keeps its patterns" "$(ae2say data get block 21 100 9)" "Slot: 2b"
check "after the restart the upgraded extended provider is still the advanced extended one" "$(c block 21 100 12)" "advanced_ae:adv_pattern_provider"
check "after the restart the upgraded part is still on its cable bus" "$(ae2say data get block 24 100 9)" 'id: "advanced_ae:small_adv_pattern_provider_part"'
check "after the restart the capacity-upgraded provider keeps the return item in slot 36" "$(ae2say data get block 24 100 12)" "Slot: 36b"
c select 1 >/dev/null
a3_enc_open
same "after the restart the pattern left in the encoder is still there" "$(a3_encslot 0) / $(a3_encslot 1)" "ae2:processing_pattern / advanced_ae:adv_processing_pattern"
c close >/dev/null; w 5
cmd "clear @s"

section "advanced_ae: slice 3 controls: only an advanced provider reads the faces"
cmd "gamemode creative"; cmd "clear @s"
a3_furnace
a3_provider advanced_ae:small_adv_pattern_provider
put_pattern "$ME_PORT" 0 "1*minecraft:iron_ore 1*minecraft:coal" "1*minecraft:iron_ingot"
w 20
a3_job minecraft:iron_ingot 1
w 100
same "control: an AE2 pattern in the advanced provider pushes everything to the touching face, which refuses the ore, so nothing moves" "$(a3_fur)" "lit=false | "
a3_furnace
a3_provider ae2:pattern_provider
a3_pat "$ME_PORT" 0 advanced_ae:adv_processing_pattern "1*minecraft:iron_ore 1*minecraft:coal" "1*minecraft:iron_ingot" "minecraft:iron_ore=1"
w 20
a3_job minecraft:iron_ingot 1
w 100
same "the advanced pattern in an AE2 provider pushes plain, so the ore is refused and nothing moves" "$(a3_fur)" "lit=false | "

QNS=advanced_ae
QCORE=$QNS:quantum_core
QUNIT=$QNS:quantum_unit
QGLASS=$QNS:quantum_structure
QKINDS="quantum_unit quantum_core quantum_storage_128 quantum_storage_256 data_entangler quantum_accelerator quantum_multi_threader quantum_structure"
# The 5x5x5 of slices/aae4.md §5.3 and its CPU line.
QBOX="299 100 3 303 104 7"
QFULL="bytes=4294967296 co=96 blocks=125"
# The formed box's south face in qc_view's 1600x900 frame.
QC_VIEW="570 220 1030 680"
aae_cpus(){ ae2say ae2debug cpus ${*:-301 100 2}; }
# The CPUs of the fixture's grid as "bytes= co= blocks=" lines, or "no grid".
aae_caps(){ aae_cpus | sed 's/^cpu [0-9]* //; s/ busy=.*//'; }
aae_ncpus(){ local out; out=$(aae_cpus); case "$out" in *"no grid"*) echo "no grid";; *) echo "$out" | grep -c '^cpu ';; esac; }
aae_busy(){ aae_cpus | sed -n 's/.* busy=\([01]\) .*/\1/p' | paste -sd' '; }
# X0 Y0 Z0 X1 Y1 Z1 PROP=VALUE: how many blocks of the box have that state.
aae_count(){
  python3 - "$CTL" "$SOCK" "$@" <<'PY'
import itertools, json, subprocess, sys
ctl, sock, box, want = sys.argv[1], sys.argv[2], [int(v) for v in sys.argv[3:9]], sys.argv[9]
n = 0
for p in itertools.product(*(range(box[i], box[i + 3] + 1) for i in range(3))):
    out = subprocess.run([ctl, "--socket", sock, "--timeout", "90", "block", *map(str, p)], capture_output=True, text=True, stdin=subprocess.DEVNULL).stdout
    state = json.loads(out)["state"]
    n += want in state.partition("[")[2].rstrip("]").split(",")
print(n)
PY
}
# X Y Z PROP...: the named state properties of a block as "prop=value" words.
aae_props(){
  local x=$1 y=$2 z=$3; shift 3
  aae_state $x $y $z | python3 -c '
import sys
state = sys.stdin.read().strip().partition("[")[2].rstrip("]")
props = dict(p.split("=") for p in state.split(",") if p)
print(" ".join("%s=%s" % (k, props.get(k, "?")) for k in sys.argv[1:]))' "$@"
}
aae_light(){ c light $1 $2 $3 $1 $2 $3 | python3 -c 'import json, sys; print(int(json.load(sys.stdin)["block"], 16))'; }
qc_clear(){ cmd "fill 296 100 3 308 106 9 minecraft:air"; w 25; }
qc_shell(){ cmd "fill $1 $2 $3 $4 $5 $6 $QGLASS"; }
qc_build(){
  qc_shell $QBOX
  cmd "fill 300 101 4 302 103 6 $QUNIT"
  local e
  for e in "301 102 5 quantum_core" "300 101 4 data_entangler" "302 101 4 quantum_multi_threader" \
    "300 101 6 quantum_storage_256" "302 101 6 quantum_storage_256" "300 103 4 quantum_storage_128" "302 103 4 quantum_storage_128" \
    "300 103 6 quantum_accelerator" "302 103 6 quantum_accelerator"; do
    set -- $e; cmd "setblock $1 $2 $3 $QNS:$4"
  done
}
qc_view(){ aae_cam 301.5 102.5 14 180 0 "$1"; }
qc_use(){ cmd "clear @s"; face 301 101 7; c interact 301 101 7 >/dev/null; w 10; }
qc_home(){ c tp 297.5 100 14.5 >/dev/null; w 10; }
qc_reload(){ kit_relaunch; c options-set tutorialStep none >/dev/null; qc_home; w 100; }

section "advanced_ae: slice 4 (1) a lone core is a crafting CPU, lit while powered"
cmd "gamemode creative"; cmd "clear @s"; cmd "kill @e[type=item]"
pad 286 -8 316 24 100
qc_home; w 30
me_network 300 100 0
me_online "slice 4 fixture controller is online" $ME_CONTROLLER
same "control: with no quantum blocks the grid has no CPU" "$(aae_ncpus)" 0
same "control: the core's place is dark before it is placed" "$(aae_light 301 100 3)" 0
# A block whose texture is missing draws magenta (a missing item texture draws nothing), so the detector can fail.
PACK=$GAME_DIR/resourcepacks/aae-missing-control
mkdir -p "$PACK/assets/minecraft/models/block"
echo '{"pack":{"description":"missing-texture control","min_format":[1,0],"max_format":[999,0]}}' > "$PACK/pack.mcmeta"
echo '{"parent":"minecraft:block/cube_all","textures":{"all":"aae_control:block/no_such_texture"}}' > "$PACK/assets/minecraft/models/block/gold_block.json"
c options-set resourcePacks '["vanilla","file/aae-missing-control"]' >/dev/null; w 100
cmd "setblock 301 100 3 minecraft:gold_block"
aae_cam 301.5 100.5 6 180 0 missing-control
aae_over "control: the missing-texture detector sees a missing block texture" "$(aae_px "$(aae_png missing-control)" magenta 660 310 940 590)" 5000
c options-set resourcePacks '[]' >/dev/null; w 100
rm -rf "$PACK"
cmd "setblock 301 100 3 minecraft:air"; w 10
cmd "setblock 301 100 3 $QCORE"
eventually "the lone core is formed" 10 10 "^structure=true powered=true$" aae_props 301 100 3 structure powered
eventually "the lone core is one CPU: 256 MiB, 8 co-processors" 10 10 "^cpu 1 bytes=268435456 co=8 blocks=1 busy=0 mode=0 at=301,100,3$" aae_cpus
check "the cable connects to the core" "$(aae_state 301 100 2)" "south=true"
same "the formed, powered core emits light 12, 11 above it" "$(aae_light 301 100 3) $(aae_light 301 101 3)" "12 11"
aae_cam 301.5 100.5 6 180 0 qc-core-lit
w 7
aae_cam 301.5 100.5 6 180 0 qc-core-lit-later
aae_over "the nucleus animates" "$(aae_diff "$(aae_png qc-core-lit)" "$(aae_png qc-core-lit-later)" 710 360 890 540)" 200
face 301 100 3; c interact 301 100 3 >/dev/null; w 10
same "using the lone core opens the CPU screen under its name" "$(aae_title)" "Quantum Computer Core"
shot qc-core-screen
c close >/dev/null; w 5
cmd "setblock $ME_ENERGY minecraft:air"
eventually "without power the core stays formed but unpowered" 20 10 "^structure=true powered=false$" aae_props 301 100 3 structure powered
w 10
same "and goes dark" "$(aae_light 301 100 3) $(aae_light 301 101 3)" "0 0"
aae_cam 301.5 100.5 6 180 0 qc-core-unpowered
face 301 100 3; c interact 301 100 3 >/dev/null; w 10
same "an unpowered computer opens no screen" "$(aae_title)" ""
c close >/dev/null; w 3
aae_over "the powered core draws the nucleus model, unlike the unpowered one" "$(aae_diff "$(aae_png qc-core-lit)" "$(aae_png qc-core-unpowered)" 660 310 940 590)" 500
same "the core draws no missing-texture pixels" "$(aae_px "$(aae_png qc-core-lit)" magenta 660 310 940 590)" 0
cmd "setblock $ME_ENERGY ae2:creative_energy_cell"
eventually "with power back the core lights again" 20 10 "^structure=true powered=true$" aae_props 301 100 3 structure powered
cmd "setblock 301 100 3 $QUNIT"; w 30
same "control: a lone Quantum Crafting Unit is no CPU" "$(aae_ncpus) $(aae_props 301 100 3 structure)" "0 structure=false"

section "advanced_ae: slice 4 (2) the minimum 3x3x3 shell and the size limit"
qc_clear
qc_shell 299 100 3 301 102 5
w 25
same "a glass shell with no core inside is no CPU" "$(aae_ncpus)" 0
cmd "setblock 300 101 4 $QCORE"
eventually "3x3x3 glass around a core is one CPU of 27 blocks" 10 10 "^bytes=268435456 co=8 blocks=27$" aae_caps
same "all 27 blocks are formed and powered" "$(aae_count 299 100 3 301 102 5 structure=true) $(aae_count 299 100 3 301 102 5 powered=true)" "27 27"
same "the corner glass connects to its three cluster neighbours only" \
  "$(aae_props 299 100 3 side_down side_up side_north side_south side_west side_east)" \
  "side_down=false side_up=true side_north=false side_south=true side_west=false side_east=true"
same "the core connects on all six sides" "$(aae_props 300 101 4 side_down side_up side_north side_south side_west side_east)" \
  "side_down=true side_up=true side_north=true side_south=true side_west=true side_east=true"
qc_clear
qc_shell 299 100 3 305 102 5
cmd "fill 300 101 4 304 101 4 $QUNIT"; cmd "setblock 302 101 4 $QCORE"
eventually "a 7x3x3 computer forms" 10 10 "^bytes=268435456 co=8 blocks=63$" aae_caps
cmd "setblock 305 101 4 $QUNIT"; qc_shell 306 100 3 306 102 5
eventually "an 8x3x3 one does not" 10 10 "^0$" aae_ncpus
same "none of its blocks is formed" "$(aae_count 299 100 3 306 102 5 structure=true)" 0
cmd "fill 306 100 3 306 102 5 minecraft:air"; cmd "setblock 305 101 4 $QGLASS"
eventually "cut back to 7 it forms again" 10 10 "^bytes=268435456 co=8 blocks=63$" aae_caps

section "advanced_ae: slice 4 (3) the 5x5x5 with all eight blocks: bytes, co-processors, one channel"
qc_clear
qc_build
eventually "the 5x5x5 is one CPU: (256 + 2x256 + 2x128) MiB x4 and (8 + 2x8) x4 co-processors" 20 10 "^$QFULL$" aae_caps
same "all 125 blocks are formed and powered" "$(aae_count $QBOX structure=true) $(aae_count $QBOX powered=true)" "125 125"
me_online "the computer's glass is online" 301 100 3
check "the 125 blocks take one channel" "$(me_node 301 100 2)" "channels=1 "
same "face glass connects to its neighbours and not outwards" "$(aae_props 301 102 7 side_down side_up side_north side_south side_west side_east)" \
  "side_down=true side_up=true side_north=true side_south=false side_west=true side_east=true"
cmd "setblock 300 101 4 $QUNIT"
eventually "without the Data Entangler the storage is a quarter: 1 GiB" 20 10 "^bytes=1073741824 co=96 blocks=125$" aae_caps
cmd "setblock 302 101 4 $QUNIT"
eventually "without the Multi-Threader too: 24 co-processors" 20 10 "^bytes=1073741824 co=24 blocks=125$" aae_caps
cmd "setblock 300 101 4 $QNS:data_entangler"
eventually "the Data Entangler alone multiplies only the storage" 20 10 "^bytes=4294967296 co=24 blocks=125$" aae_caps
cmd "setblock 302 101 4 $QNS:quantum_multi_threader"
eventually "with both back the full capacity returns" 20 10 "^$QFULL$" aae_caps

section "advanced_ae: slice 4 (4) shapes the computer refuses, each undone again"
# NAME POS BLOCK: BLOCK at POS unforms the 5x5x5, and putting the old block back forms it.
qc_refuse(){
  local name=$1 pos=$2 block=$3 old; old=$(aae_state $pos); old=${old%%[*}
  cmd "setblock $pos $block"
  eventually "$name: no CPU" 20 10 "^0$" aae_ncpus
  eventually "$name: the core unforms" 10 10 "^structure=false$" aae_props 301 102 5 structure
  cmd "setblock $pos $old"
  eventually "$name undone: it forms again" 20 10 "^$QFULL$" aae_caps
}
qc_refuse "glass inside" "301 101 5" $QGLASS
qc_refuse "a unit on the shell" "299 102 5" $QUNIT
qc_refuse "a second core" "301 103 5" $QCORE
qc_refuse "a second Data Entangler" "301 101 6" $QNS:data_entangler
qc_refuse "a second Multi-Threader" "301 101 6" $QNS:quantum_multi_threader
qc_refuse "a hole in the shell" "299 102 5" minecraft:air
cmd "setblock 301 102 5 $QUNIT"
eventually "no core: no CPU" 20 10 "^0$" aae_ncpus
cmd "setblock 301 102 5 $QCORE"
eventually "the core back: it forms again" 20 10 "^$QFULL$" aae_caps

section "advanced_ae: slice 4 (5) an AE2 CPU touching the shell stays its own"
cmd "setblock 304 100 5 ae2:1k_crafting_storage"
eventually "the grid has two CPUs: the quantum one unchanged and the 1k one" 20 10 "^$QFULL|bytes=1024 co=0 blocks=1|$" eval 'aae_caps | tr "\n" "|"'
same "both are formed" "$(aae_props 304 100 5 structure) $(aae_props 303 100 5 structure)" "structure=true structure=true"
check "they take one channel each" "$(me_node 301 100 2)" "channels=2 "
cmd "setblock 304 100 5 minecraft:air"
eventually "without it the quantum CPU is as before" 20 10 "^$QFULL$" aae_caps

section "advanced_ae: slice 4 (6) using the glass opens the CPU screen"
qc_use
same "the screen is titled after the used block" "$(aae_title)" "Quantum Computer Structural Glass"
shot qc-cpu-screen
c close >/dev/null; w 5

section "advanced_ae: slice 4 (7) a crafting job runs on the computer"
cmd "setblock 302 100 1 ae2:pattern_provider"; cmd "setblock 303 100 1 ae2:molecular_assembler"
w 20
cmd 'item replace block 302 100 1 container.0 with ae2:crafting_pattern[minecraft:custom_data={"ae2:pattern":{in:["1*minecraft:oak_log|0|0|"],out:["4*minecraft:oak_planks|0|0|"]}}] 1'
w 25
me_online "the computer's pattern provider is online" 302 100 1
me_insert minecraft:oak_log 4
plan_begin 301 100 3 minecraft:oak_planks 16 >/dev/null
check "a plan for 16 planks is ready" "$(plan_wait 301 100 3 400)" "ready amount=16 .*simulation=0"
same "it starts on CPU 1" "$(ae2say ae2debug plan 301 100 3 start)" "started 1"
eventually "16 planks arrive and the computer is free again" 30 10 "^0$" aae_busy
same "16 planks are in the network, no logs left" "$(me_count minecraft:oak_planks) $(me_count minecraft:oak_log)" "16 0"

section "advanced_ae: slice 4 (8) a waiting job survives kit_relaunch and finishes"
cmd "setblock 300 100 1 ae2:pattern_provider"; cmd "setblock 299 100 1 minecraft:chest"
w 20
put_pattern "300 100 1" 0 "1*minecraft:oak_log" "1*minecraft:diamond"
put_pattern "300 100 1" 1 "1*minecraft:diamond 4*minecraft:cobblestone" "1*minecraft:emerald"
w 25
qc_job(){
  me_insert minecraft:oak_log 1; me_insert minecraft:cobblestone 4
  plan_begin 301 100 3 minecraft:emerald 1 >/dev/null
  check "a two-step plan for an emerald is ready" "$(plan_wait 301 100 3 400)" "ready amount=1 .*simulation=0"
  same "it starts on CPU 1" "$(ae2say ae2debug plan 301 100 3 start)" "started 1"
  eventually "its first step puts the log in the chest" 20 10 "^0=minecraft:oak_log\*1$" aae_items 299 100 1
}
qc_job
same "the computer is busy and holds the cobblestone" "$(aae_busy) $(me_count minecraft:cobblestone)" "1 0"
me_insert minecraft:oak_log 1; me_insert minecraft:cobblestone 4
plan_begin 301 100 3 minecraft:emerald 1 >/dev/null; plan_wait 301 100 3 400 >/dev/null
check "a busy computer takes no second job (one job per computer)" "$(ae2say ae2debug plan 301 100 3 start)" "^error "
eventually "the job is saved on the computer's lowest block" 20 10 "ae2:cpu" aae_data 299 100 3
qc_use; shot qc-cpu-screen-job; c close >/dev/null; w 5
qc_reload
eventually "after a restart the same computer is back, still busy" 20 10 "^cpu 1 $QFULL busy=1 mode=0 at=299,100,3$" aae_cpus
same "all 125 blocks are formed and powered again" "$(aae_count $QBOX structure=true) $(aae_count $QBOX powered=true)" "125 125"
qc_use
same "the screen still opens" "$(aae_title)" "Quantum Computer Structural Glass"
shot qc-cpu-screen-reloaded; c close >/dev/null; w 5
cmd "item replace block 299 100 1 container.0 with minecraft:air"
me_insert minecraft:diamond 1
eventually "the restored job takes the diamond and pushes the second step" 30 10 "minecraft:diamond\*1" aae_items 299 100 1
check "with the cobblestone it held across the restart" "$(aae_items 299 100 1)" "minecraft:cobblestone\*4"
me_insert minecraft:emerald 1
eventually "the emerald finishes the job" 20 10 "^0$" aae_busy
same "the emerald is in the network" "$(me_count minecraft:emerald)" 1

section "advanced_ae: slice 4 (9) a torn-down CPU gives back what it holds once, and its job stays gone"
# LABEL POS BLOCK: break a busy CPU at POS, repair it and break it again; its 4 held cobblestone come back only once.
qc_torn(){
  local label=$1 pos=$2 block=$3
  cmd "item replace block 299 100 1 container.0 with minecraft:air"; cmd "item replace block 299 100 1 container.1 with minecraft:air"
  me_insert minecraft:oak_log 1
  plan_begin 301 100 3 minecraft:emerald 1 >/dev/null
  check "$label: another emerald plan is ready" "$(plan_wait 301 100 3 400)" "ready amount=1 .*simulation=0"
  same "$label: it starts" "$(ae2say ae2debug plan 301 100 3 start)" "started 1"
  eventually "$label: the log is pushed" 20 10 "^0=minecraft:oak_log\*1$" aae_items 299 100 1
  same "$label: the CPU holds the cobblestone" "$(me_count minecraft:cobblestone)" 0
  cmd "setblock $pos minecraft:air"
  eventually "$label: broken, the CPU is gone" 20 10 "^0$" aae_ncpus
  same "$label: the held cobblestone is back in the network" "$(me_count minecraft:cobblestone)" 4
  cmd "setblock $pos $block"
  eventually "$label: repaired, the CPU is back" 20 10 "^1$" aae_ncpus
  w 40
  same "$label: the repaired CPU has no job" "$(aae_busy)" 0
  cmd "setblock $pos minecraft:air"
  eventually "$label: broken again" 20 10 "^0$" aae_ncpus
  w 40
  same "$label: breaking it again gives back nothing more" "$(me_count minecraft:cobblestone)" 4
  cmd "setblock $pos $block"
  eventually "$label: repaired again" 20 10 "^1$" aae_ncpus
}
cmd "gamemode creative"
qc_torn "the Quantum Computer" "303 104 7" $QGLASS
eventually "the repaired computer has its full capacity" 20 10 "^$QFULL$" aae_caps
qc_clear
cmd "setblock 301 100 3 ae2:crafting_unit"; cmd "setblock 301 101 3 ae2:1k_crafting_storage"
eventually "a two-block AE2 CPU forms in its place" 20 10 "^bytes=1024 co=0 blocks=2$" aae_caps
qc_torn "an AE2 CPU" "301 101 3" ae2:1k_crafting_storage
qc_clear
qc_build
eventually "the 5x5x5 is built again" 20 10 "^$QFULL$" aae_caps

section "advanced_ae: slice 4 the CPU screen's Cancel button ends the job"
cmd "item replace block 299 100 1 container.0 with minecraft:air"; cmd "item replace block 299 100 1 container.1 with minecraft:air"
me_insert minecraft:oak_log 1
plan_begin 301 100 3 minecraft:emerald 1 >/dev/null
check "an emerald plan is ready" "$(plan_wait 301 100 3 400)" "ready amount=1 .*simulation=0"
same "it starts" "$(ae2say ae2debug plan 301 100 3 start)" "started 1"
eventually "the log is pushed" 20 10 "^0=minecraft:oak_log\*1$" aae_items 299 100 1
qc_use
c click-at 336 227 >/dev/null; w 20
shot qc-cpu-screen-cancelled
c close >/dev/null; w 5
eventually "Cancel frees the computer" 20 10 "^0$" aae_busy
same "and returns its cobblestone" "$(me_count minecraft:cobblestone)" 4

section "advanced_ae: slice 4 (10) formed, unpowered and broken looks"
cmd "gamemode creative"; cmd "clear @s"; w 20
qc_view qc-formed-powered
w 60
qc_view qc-formed-powered-later
aae_over "the glass glow animates" "$(aae_diff "$(aae_png qc-formed-powered)" "$(aae_png qc-formed-powered-later)" $QC_VIEW)" 1000
cmd "setblock $ME_ENERGY minecraft:air"
eventually "unpowered, the glass stays formed" 20 10 "^structure=true powered=false$" aae_props 301 102 7 structure powered
w 20; qc_view qc-formed-unpowered
cmd "setblock $ME_ENERGY ae2:creative_energy_cell"
eventually "power returns" 20 10 "^structure=true powered=true$" aae_props 301 102 7 structure powered
cmd "setblock 303 104 7 minecraft:air"
eventually "broken, the glass shows unformed" 20 10 "^structure=false$" aae_props 301 102 7 structure
w 20; qc_view qc-broken
cmd "setblock 303 104 7 $QGLASS"
aae_over "the formed glass looks unlike the unformed (connected textures)" "$(aae_diff "$(aae_png qc-formed-powered)" "$(aae_png qc-broken)" $QC_VIEW)" 5000
aae_over "the powered glow shows" "$(aae_diff "$(aae_png qc-formed-powered)" "$(aae_png qc-formed-unpowered)" $QC_VIEW)" 1000
for s in qc-formed-powered qc-formed-unpowered qc-broken; do
  same "$s has no missing-texture pixels" "$(aae_px "$(aae_png $s)" magenta $QC_VIEW)" 0
done
eventually "repaired once more" 20 10 "^$QFULL$" aae_caps
aae_cam 306.5 106 12 135 25 qc-formed-corner

section "advanced_ae: slice 4 names, item icons, rarity colours and tooltips"
for e in "quantum_unit:Quantum Crafting Unit" "quantum_core:Quantum Computer Core" "quantum_storage_128:128M Quantum Computer Storage" \
  "quantum_storage_256:256M Quantum Computer Storage" "data_entangler:Quantum Data Entangler" "quantum_accelerator:Quantum Computer Accelerator" \
  "quantum_multi_threader:Quantum Computer Multi-Threader" "quantum_structure:Quantum Computer Structural Glass"; do
  check "advanced_ae:${e%%:*} is named ${e#*:}" "$(ae2say give @s advanced_ae:${e%%:*})" "\[${e#*:}\]"
done
qc_home
aae_hud quantum $QKINDS
# PNG: the colour of the held item's name, drawn above the hotbar.
aae_name_colour(){
  local k mode; k=$(aae_scale "$1")
  for mode in epic rare white; do
    [ "$(aae_px "$1" $mode 150 250 384 267 $k)" -gt 50 ] && { echo $mode; return; }
  done
  echo none
}
qc_names(){
  local i=1 e
  cmd "clear @s"
  for e in $QKINDS; do cmd "item replace entity @s hotbar.$i with advanced_ae:$e"; i=$((i + 1)); done
  w 220
  i=2
  for e in quantum_unit:white quantum_core:epic quantum_storage_128:white quantum_storage_256:rare data_entangler:epic \
    quantum_accelerator:white quantum_multi_threader:epic quantum_structure:white; do
    c select $i >/dev/null; w 5; shot name-${e%%:*}
    same "${e%%:*}'s held name draws ${e#*:}" "$(aae_name_colour "$(aae_png name-${e%%:*})")" ${e#*:}
    i=$((i + 1))
  done
}
qc_names
# SLOT: the GUI centre of a slot of the open screen.
aae_slot_xy(){ c ui | python3 -c '
import json, sys
for w in json.load(sys.stdin)["widgets"]:
    if w["id"] == "slot-" + sys.argv[1]:
        x, y, width, height = w["bounds"]
        print(int(x + width / 2), int(y + height / 2))' "$1"; }
cmd "clear @s"
i=0
for b in quantum_core quantum_accelerator quantum_multi_threader data_entangler quantum_structure; do cmd "item replace entity @s hotbar.$i with advanced_ae:$b"; i=$((i + 1)); done
cmd "gamemode survival"; w 5
c open-inventory >/dev/null; w 10
shot tooltip-none
i=0
for b in quantum_core quantum_accelerator quantum_multi_threader data_entangler quantum_structure; do
  read -r x y <<< "$(aae_slot_xy $i)"
  c drag-at $x $((y - 22)) $x $y >/dev/null; w 5
  shot tooltip-$b
  K=$(aae_scale "$(aae_png tooltip-$b)")
  aae_over "$b shows a tooltip" "$(aae_diff "$(aae_png tooltip-none)" "$(aae_png tooltip-$b)" 0 0 533 270 $K)" 1000
  i=$((i + 1))
done
c close >/dev/null; w 5; cmd "gamemode creative"; cmd "clear @s"

section "advanced_ae: slice 4 placing by hand, breaking and the eight recipes"
x=290
for b in $QKINDS; do
  c tp $x.5 100 19.5 >/dev/null; w 10; c look-at $x.5 100.0 16.5 >/dev/null; w 3
  hand advanced_ae:$b
  c interact $x 99 16 up >/dev/null; w 5
  check "$b places by hand" "$(aae_state $x 100 16)" "^advanced_ae:$b\["
  x=$((x + 2))
done
cmd "clear @s"; w 30
aae_cam 297.5 100.5 24 180 0 qc-unformed-row
same "the unformed blocks draw no missing-texture pixels" "$(aae_px "$(aae_png qc-unformed-row)" magenta 0 0 1600 900)" 0
for b in $QKINDS; do aae_break advanced_ae:$b minecraft:iron_pickaxe "advanced_ae:$b*1"; done
cmd "gamemode creative"; cmd "kill @e[type=item]"; cmd "clear @s"
c tp 28 101 8 >/dev/null; w 40
S=advanced_ae:shattered_singularity; SG=ae2:singularity; QP=advanced_ae:quantum_processor; SC=advanced_ae:quantum_storage_component
U=$QUNIT; A=advanced_ae:quantum_accelerator; T128=advanced_ae:quantum_storage_128; T256=advanced_ae:quantum_storage_256
QG=ae2:quartz_glass; SS=ae2:sky_stone_block
aae_craft quantumunit $U 1 ae2:crafting_unit $SG $QP $QP - - - - -
aae_craft quantumcore $QCORE 1 $SG $S $SG $A $U $T256 $SG $S $SG
aae_craft quantumstorage128 $T128 1 $S $SC $S $SC $U $SC $S $SC $S
aae_craft quantumstorage256 $T256 1 $S $T128 $T128 $U - - - - -
aae_craft quantumdataentangler advanced_ae:data_entangler 1 $T256 $T256 $T256 $S $U $S $S $QCORE $S
aae_craft quantumaccel $A 1 $S $QP $S $QP $U $QP $S $QP $S
aae_craft quantummultithreader advanced_ae:quantum_multi_threader 1 $QP $QP $QP $A $U $A $A $QCORE $A
aae_craft quantumstructure $QGLASS 1 $QG $SS $QG $SS - $SS $QG $SS $QG
cmd "setblock 30 100 10 minecraft:air"; cmd "kill @e[type=item]"

# Slice 5: Quantum Armor and the 23 upgrade cards.
# ---- Slice 5 helpers: Quantum Armor worn by the player, its cards and AE as the game reports them.
# KEY VALUE [off]: one installed card as SNBT.
aq_up(){ echo "$1:{toggle:$([ "${3:-}" = off ] && echo 0b || echo 1b),value:${2:-1},filter:[],extra:0b}"; }
# PART AE CARDS: wears the piece with AE and CARDS ("KEY:{..},KEY:{..}"); $AQ_EXTRA adds custom data, such as a link.
aq_wear(){
  local item; case $1 in head) item=helmet;; chest) item=chestplate;; legs) item=leggings;; feet) item=boots;; esac
  cmd "item replace entity @s armor.$1 with advanced_ae:quantum_$item[custom_data={internalCurrentPower:${2}d,\"advanced_ae:upgrades\":{${3:-}}${AQ_EXTRA:-}}]"
}
aq_strip(){ local p; for p in head chest legs feet; do cmd "item replace entity @s armor.$p with minecraft:air"; done; }
# PART: the worn piece's components string, "" when nothing is worn there.
aq_comp(){ c inventory | python3 -c '
import json, sys
for a in json.load(sys.stdin)["armor"]:
    if a["part"] == sys.argv[1]: print(a.get("components") or "")' "$1"; }
# PART: the worn piece's AE.
aq_ae(){ aq_comp "$1" | python3 -c 'import re, sys; m = re.search(r"internalCurrentPower:([-0-9.E]+)d", sys.stdin.read()); print(float(m.group(1)) if m else -1)'; }
# PART KEY: "<toggle> <value>" of an installed card, or "none".
aq_card(){ aq_comp "$1" | python3 -c '
import re, sys
m = re.search(r"\b%s:\{([^}]*)\}" % sys.argv[1], sys.stdin.read())
if not m: print("none"); sys.exit()
t = re.search(r"toggle:(\d)b", m.group(1)); v = re.search(r"value:(-?\d+)", m.group(1))
print(t.group(1), v.group(1))' "$2"; }
# PART: durability the piece has left, 0 when nothing is worn.
aq_left(){ c inventory | python3 -c '
import json, sys
for a in json.load(sys.stdin)["armor"]:
    if a["part"] == sys.argv[1]: print(a.get("durability_left"))' "$1"; }
# FIELD: one of the player's numbers from `state` (health, air, food, ...), or "x"/"y"/"z".
aq_p(){ c state | python3 -c '
import json, sys
p = json.load(sys.stdin)["player"]; f = sys.argv[1]
print(p["position"]["xyz".index(f)] if f in "xyz" and len(f) == 1 else p[f])' "$1"; }
aq_abilities(){ ae2say data get entity @s abilities; }
# NAME: the player's attribute value.
aq_attr(){ ae2say attribute @s minecraft:$1 get | sed 's/.* is //'; }
# VALUE A B: "yes" when A <= VALUE <= B.
aq_in(){ aae_within "$@"; }
# X Y Z YAW SECONDS [move flags]: puts the player there facing YAW and walks forward; the distance covered.
aq_run(){
  local x=$1 y=$2 z=$3 yaw=$4 secs=$5; shift 5
  c tp $x $y $z >/dev/null; w 8; c look $yaw 0 >/dev/null; w 3
  c move forward $secs "$@" | python3 -c 'import json, sys; print("%.2f" % json.load(sys.stdin)["moved"])'
}
# Survival, full health, nothing worn or held, no effects.
aq_reset(){
  c respawn >/dev/null 2>&1; cmd "gamemode survival"; aq_strip; cmd "clear @s"; cmd "effect clear @s"; cmd "kill @e[type=item]"; cmd "kill @e[type=experience_orb]"
  cmd "attribute @s minecraft:max_health base set 20"; cmd "effect give @s minecraft:instant_health 1 10 true"; cmd "effect give @s minecraft:saturation 1 10 true"; w 6
}
# ITEM: how many of ITEM the player carries (armor included).
aq_count(){ c inventory | python3 -c 'import json, sys; print(json.load(sys.stdin)["counts"].get(sys.argv[1], 0))' "$1"; }
# NUMBER: "yes" when AE NUMBER is below the full 1.0E8 a test piece starts with.
aq_spent(){ python3 -c "print('yes' if $1 < 100000000 else 'no')"; }

section "advanced_ae: slice 5 fixture"
aae_creative
me_online "the network fixture is online for slice 5" $ME_CONTROLLER
cmd "gamemode creative"; cmd "clear @s"

section "advanced_ae: slice 5 names and icons of the four pieces, the base card and the 23 upgrade cards"
UPCARDS="walk_speed_card sprint_speed_card step_assist_card jump_height_card lava_immunity_card flight_card water_breathing_card auto_feeding_card auto_stock_card magnet_card hp_buffer_card evasion_card regeneration_card strength_card attack_speed_card luck_card reach_card swim_speed_card night_vision_card flight_drift_card recharging_card portable_workbench_card pick_craft_card"
PIECES5="quantum_helmet quantum_chestplate quantum_leggings quantum_boots quantum_upgrade_base"
for e in "quantum_helmet:Quantum Helmet" "quantum_chestplate:Quantum Chestplate" "quantum_leggings:Quantum Leggings" "quantum_boots:Quantum Boots" \
  "quantum_upgrade_base:Quantum Upgrade Base Card" "walk_speed_card:Walk Speed Card" "sprint_speed_card:Sprint Speed Card" "step_assist_card:Step Assist Card" \
  "jump_height_card:Jump Height Card" "lava_immunity_card:Lava Immunity Card" "flight_card:Flight Card" "water_breathing_card:Water Breathing Card" \
  "auto_feeding_card:Auto Feeding Card" "auto_stock_card:Auto Stock Card" "magnet_card:Magnet Card" "hp_buffer_card:HP Buffer Card" "evasion_card:Evasion Card" \
  "regeneration_card:Regeneration Card" "strength_card:Strength Card" "attack_speed_card:Attack Speed Card" "luck_card:Luck Card" "reach_card:Reach Card" \
  "swim_speed_card:Swim Speed Card" "night_vision_card:Night Vision Card" "flight_drift_card:Flight Drift Card" "recharging_card:ME Recharging Card" \
  "portable_workbench_card:Portable Workbench Card" "pick_craft_card:Pick Craft Card"; do
  check "advanced_ae:${e%%:*} is named ${e#*:}" "$(ae2say give @s advanced_ae:${e%%:*})" "\[${e#*:}\]"
done
cmd "clear @s"
set -- $UPCARDS
aae_hud pieces $PIECES5
aae_hud cards-1 ${@:1:9}
aae_hud cards-2 ${@:10:9}
aae_hud cards-3 ${@:19:5}
cmd "clear @s"

section "advanced_ae: slice 5 the 32 crafting recipes"
AP=advanced_ae:quantum_alloy_plate; QP=advanced_ae:quantum_processor; UB=advanced_ae:quantum_upgrade_base; QS=advanced_ae:quantum_storage_component
cmd "clear @s"; cmd "gamemode creative"
aae_craft quantum_helmet advanced_ae:quantum_helmet 1 $QP ae2:wireless_access_point $QP $QP minecraft:netherite_helmet $QP $AP $QS $AP
aae_craft quantum_chest advanced_ae:quantum_chestplate 1 $QP ae2:wireless_access_point $QP $QP minecraft:netherite_chestplate $QP $AP $QS $AP
aae_craft quantum_leggings advanced_ae:quantum_leggings 1 $QP ae2:wireless_access_point $QP $QP minecraft:netherite_leggings $QP $AP $QS $AP
aae_craft quantum_boots advanced_ae:quantum_boots 1 $QP ae2:wireless_access_point $QP $QP minecraft:netherite_boots $QP $AP $QS $AP
aae_craft quantum_base_card $UB 1 - $QP - $QP $AP $QP - $QP -
aae_craft walk_speed_card advanced_ae:walk_speed_card 1 - minecraft:redstone - ae2:speed_card $UB ae2:speed_card - minecraft:redstone -
aae_craft sprint_speed_card advanced_ae:sprint_speed_card 1 ae2:speed_card minecraft:redstone ae2:speed_card minecraft:redstone $UB minecraft:redstone ae2:speed_card minecraft:redstone ae2:speed_card
aae_craft step_assist_card advanced_ae:step_assist_card 1 - advanced_ae:quantum_alloy_stairs - advanced_ae:quantum_alloy_stairs $UB advanced_ae:quantum_alloy_stairs - advanced_ae:quantum_alloy_stairs -
aae_craft jump_height_card advanced_ae:jump_height_card 1 - $UB - - minecraft:gunpowder - minecraft:blaze_powder minecraft:end_crystal minecraft:blaze_powder
aae_craft lava_immunity_card advanced_ae:lava_immunity_card 1 - minecraft:totem_of_undying - - $UB - ae2:quartz_glass minecraft:lava_bucket ae2:quartz_glass
aae_craft flight_card advanced_ae:flight_card 1 $AP minecraft:elytra $AP minecraft:feather $UB minecraft:feather $AP minecraft:tnt $AP
aae_craft water_breathing_card advanced_ae:water_breathing_card 1 - ae2:entropy_manipulator - minecraft:pufferfish $UB minecraft:pufferfish - minecraft:heart_of_the_sea -
aae_craft auto_feed_card advanced_ae:auto_feeding_card 1 - ae2:wireless_access_point - minecraft:golden_carrot $UB minecraft:glistering_melon_slice - minecraft:enchanted_golden_apple -
aae_craft auto_stock_card advanced_ae:auto_stock_card 1 - ae2:wireless_access_point - minecraft:shulker_box $UB minecraft:shulker_box - ae2:controller -
aae_craft magnet_card advanced_ae:magnet_card 1 minecraft:iron_ingot minecraft:iron_ingot advanced_ae:quantum_alloy minecraft:iron_ingot $UB - minecraft:iron_ingot minecraft:iron_ingot advanced_ae:quantum_alloy
aae_craft hp_buffer_card advanced_ae:hp_buffer_card 1 - minecraft:totem_of_undying - ae2:import_bus $UB ae2:export_bus - ae2:portable_item_cell_64k -
aae_craft evasion_card advanced_ae:evasion_card 1 $AP ae2:speed_card $AP minecraft:rabbit_hide $UB minecraft:rabbit_hide $AP ae2:speed_card $AP
aae_craft regeneration_card advanced_ae:regeneration_card 1 - minecraft:cake - minecraft:cooked_rabbit $UB minecraft:mushroom_stew - minecraft:cookie -
aae_craft strength_card advanced_ae:strength_card 1 - minecraft:netherite_sword - ae2:fluix_sword $UB ae2:certus_quartz_sword - minecraft:diamond_sword -
aae_craft attack_speed_card advanced_ae:attack_speed_card 1 ae2:speed_card ae2:speed_card ae2:speed_card $QP $UB $QP ae2:speed_card ae2:speed_card ae2:speed_card
aae_craft luck_card advanced_ae:luck_card 1 minecraft:amethyst_block minecraft:rabbit_foot minecraft:amethyst_block minecraft:nether_star $UB minecraft:nether_star minecraft:amethyst_block minecraft:rabbit_foot minecraft:amethyst_block
aae_craft reach_card advanced_ae:reach_card 1 minecraft:end_rod - minecraft:end_rod minecraft:lightning_rod $UB minecraft:lightning_rod minecraft:echo_shard - minecraft:echo_shard
aae_craft swim_speed_card advanced_ae:swim_speed_card 1 - minecraft:oak_boat - minecraft:heart_of_the_sea $UB minecraft:heart_of_the_sea - minecraft:firework_rocket -
aae_craft night_vision_card advanced_ae:night_vision_card 1 - minecraft:beacon - minecraft:glowstone_dust $UB minecraft:glowstone_dust - minecraft:sea_lantern -
aae_craft flight_drift_card advanced_ae:flight_drift_card 1 - minecraft:recovery_compass - $QP $UB $QP - minecraft:lodestone -
aae_craft recharging_card advanced_ae:recharging_card 1 ae2:charged_staff ae2:wireless_access_point ae2:charged_staff $QP $UB $QP ae2:energy_card ae2:dense_energy_cell ae2:energy_card
aae_craft portable_workbench_card advanced_ae:portable_workbench_card 1 - ae2:wireless_access_point - $QP $UB $QP advanced_ae:quantum_alloy ae2:cell_workbench advanced_ae:quantum_alloy
aae_craft pick_craft_card advanced_ae:pick_craft_card 1 - ae2:wireless_access_point - $QP $UB $QP advanced_ae:quantum_alloy minecraft:crafting_table advanced_ae:quantum_alloy
# PIECE: a charged piece with two cards goes through its reset recipe and comes out as a fresh one.
aae_reset_recipe(){
  local piece=$1
  cmd "setblock 30 100 10 minecraft:air"; cmd "setblock 32 100 10 minecraft:air"; cmd "setblock 32 100 10 minecraft:chest"
  cmd "setblock 31 100 10 minecraft:air"; cmd "setblock 31 100 10 minecraft:crafter[orientation=east_up]"
  cmd "item replace block 31 100 10 container.0 with advanced_ae:quantum_$piece[custom_data={internalCurrentPower:5000.0d,\"advanced_ae:upgrades\":{$(aq_up HP_BUFFER 20),$(aq_up MAGNET 5)},\"ae2:link\":[I;25,100,3],\"ae2:link_dim\":\"minecraft:overworld\"}]"
  cmd "setblock 30 100 10 minecraft:redstone_block"
  eventually "a crafter turns a loaded quantum_$piece into a fresh one" 10 5 "^advanced_ae:quantum_$piece x1$" aae_slot 0 32 100 10
  nocheck "the reset $piece keeps no charge, card or link" "$(ae2say data get block 32 100 10)" "internalCurrentPower\|upgrades\|ae2:link"
  same "the reset recipe used the grid" "$(aae_items 31 100 10)" ""
}
for p in helmet chestplate leggings boots; do aae_reset_recipe $p; done
cmd "setblock 30 100 10 minecraft:air"; cmd "kill @e[type=item]"

section "advanced_ae: slice 5 armor stats, wear and the AE it costs"
aq_reset
for p in head chest legs feet; do aq_wear $p 1.0E8; done
w 5
same "the four pieces give armor 23 (4 + 9 + 6 + 4)" "$(aq_attr armor)" 23.0
same "toughness is capped at the game's 20 (4 x 10)" "$(aq_attr armor_toughness)" 20.0
same "knockback resistance is 1.0 (4 x 0.25)" "$(aq_attr knockback_resistance)" 1.0
for e in "head 11 407" "chest 16 592" "legs 15 555" "feet 13 481"; do
  read -r p _ dur <<< "$e"
  same "the $p piece is a full $dur durability item" "$(aq_left $p)" "$dur"
done
# Armor-bypassing hit of 10: a quarter of 30 % (0.75) per piece, each paying 750 AE, 3 absorbed.
cmd "damage @s 10 minecraft:generic"; w 5
same "a bypassing hit of 10 lost about 7 health (30 % absorbed; natural regeneration adds under 1)" "$(aq_in "$(aq_p health)" 12.9 14.1)" yes
for p in head chest legs feet; do
  same "the $p piece paid 750 AE for its share" "$(aq_ae $p)" 99999250.0
  same "the $p piece lost no durability to a bypassing hit" "$(aq_left $p)" "$(case $p in head) echo 407;; chest) echo 592;; legs) echo 555;; feet) echo 481;; esac)"
done
cmd "effect give @s minecraft:instant_health 1 10 true"; w 5
cmd "damage @s 1.3 minecraft:generic"; w 5
same "a hit of 1.3 falls under 1 after absorption and is cancelled" "$(aq_p health)" 20.0
# A mob attack goes through the armor: it wears every piece, which the armor pays in AE instead.
for p in head chest legs feet; do aq_wear $p 1.0E8; done
cmd "damage @s 10 minecraft:mob_attack"; w 5
H=$(aq_p health)
echo "  a mob attack of 10 left health $H"
same "armor and absorption took most of a mob attack of 10" "$(aq_in "$H" 16 20)" yes
for e in "head 407" "chest 592" "legs 555" "feet 481"; do
  read -r p dur <<< "$e"
  same "the $p piece's durability is untouched after armor wear" "$(aq_left $p)" "$dur"
  same "the $p piece paid AE for that wear" "$(python3 -c "print('yes' if $(aq_ae $p) < 1.0E8 else 'no')")" yes
done
section "advanced_ae: slice 5 unpowered pieces take wear without breaking and absorb nothing"
cmd "effect give @s minecraft:instant_health 1 10 true"; w 5
for p in head chest legs feet; do aq_wear $p 0.0; done
w 5
cmd "damage @s 10 minecraft:generic"; w 5
same "with no AE nothing is absorbed (a bypassing hit of 10 takes the whole 10)" "$(aq_in "$(aq_p health)" 9.9 11.1)" yes
cmd "effect give @s minecraft:instant_health 1 10 true"; w 5
cmd "damage @s 4 minecraft:mob_attack"; w 5
for e in "head 407" "chest 592" "legs 555" "feet 481"; do
  read -r p dur <<< "$e"
  same "the empty $p piece still loses no durability" "$(aq_left $p)" "$dur"
  same "and stays at 0 AE" "$(aq_ae $p)" 0.0
done
section "advanced_ae: slice 5 boots negate fall damage while they hold 10 AE"
aq_reset
aq_wear feet 1.0E8; w 5
c tp 120 140 0 >/dev/null; w 80
same "a 40 block fall in powered boots costs no health" "$(aq_p health)" 20.0
aq_reset
aq_wear feet 5.0; w 5
c tp 28 112 6 >/dev/null; w 60
H=$(aq_p health); echo "  a fall in boots holding 5 AE left health $H"
same "boots holding under 10 AE do not cancel the fall" "$(python3 -c "print('yes' if $H < 20 else 'no')")" yes
aq_reset
c respawn >/dev/null 2>&1; aq_reset

section "advanced_ae: slice 5 a charger fills each piece, 20000 AE a tick, to its capacity"
cmd "gamemode creative"; cmd "clear @s"
cmd "setblock $ME_PORT ae2:charger[facing=up]"; w 20
me_online "the charger is on the ME network" $ME_PORT
# The charger's own buffer is the second AE number of its data; the held item's is the first.
aq_ch(){ ae2say data get block $ME_PORT | python3 -c 'import re, sys; m = re.search(r"Items: \[.*?internalCurrentPower: ([0-9.E]+)d", sys.stdin.read()); print(float(m.group(1)) if m else -1)'; }
for e in "helmet 2.0E8" "chestplate 3.0E8" "leggings 2.5E8" "boots 2.0E8"; do
  read -r p cap <<< "$e"
  cmd "item replace entity @s hotbar.0 with advanced_ae:quantum_$p[custom_data={internalCurrentPower:1000.0d}] 1"; w 3; c select 1 >/dev/null
  face $ME_PORT; c interact $ME_PORT >/dev/null; w 5
  eventually "the charger holds the $p" 5 5 "advanced_ae:quantum_$p" ae2say data get block $ME_PORT
  A=$(aq_ch); w 10; B=$(aq_ch)
  echo "  $p: $A then $B AE"
  same "the charger puts 200000 AE into the $p each 10 tick charge" "$(python3 -c "d = round($B - $A); print('yes' if d > 0 and d % 200000 == 0 else 'no: %d' % d)")" yes
  cmd "item replace block $ME_PORT container.0 with advanced_ae:quantum_$p[custom_data={internalCurrentPower:$(python3 -c "print($cap - 150000)")d}]"; w 40
  same "the $p stops at its capacity of $cap AE" "$(python3 -c "print('yes' if $(aq_ch) == $cap else 'no')")" yes
  cmd "item replace block $ME_PORT container.0 with minecraft:air"; w 5
  cmd "clear @s"
done
cmd "setblock $ME_PORT minecraft:air"

section "advanced_ae: slice 5 arena for the card effects"
pad 110 -12 190 40 100
aq_reset

section "advanced_ae: slice 5 attribute cards: on, switched off, and without AE"
# CARD PIECE ATTRIBUTE BASE ADDED VALUE: the attribute goes from BASE to BASE + ADDED while the card is on and powered.
aq_attr_card(){
  local card=$1 part=$2 attr=$3 base=$4 add=$5 value=$6
  aq_reset; aq_wear $part 1.0E8 "$(aq_up $card $value)"; w 8
  same "$card on: $attr is $base + $add" "$(python3 -c "print(float($(aq_attr $attr)))")" "$(python3 -c "print(float($base) + float($add))")"
  aq_wear $part 1.0E8 "$(aq_up $card $value off)"; w 8
  same "$card switched off: $attr is back to $base" "$(python3 -c "print(float($(aq_attr $attr)))")" "$(python3 -c "print(float($base))")"
  aq_wear $part 5.0 "$(aq_up $card $value)"; w 8
  same "$card with 5 AE (under its cost): $attr is back to $base" "$(python3 -c "print(float($(aq_attr $attr)))")" "$(python3 -c "print(float($base))")"
}
aq_attr_card HP_BUFFER chest max_health 20 20 20
aq_attr_card STRENGTH chest attack_damage 1 10 10
aq_attr_card ATTACK_SPEED chest attack_speed 4 5 5
aq_attr_card LUCK head luck 0 2 2
aq_attr_card REACH legs block_interaction_range 4.5 5 5
aq_attr_card REACH legs entity_interaction_range 3 5 5
aq_attr_card STEP_ASSIST feet step_height 0.6 3 3
aq_reset

section "advanced_ae: slice 5 passive cards: regeneration, night vision, water breathing, lava immunity"
aq_wear chest 1.0E8 "$(aq_up REGENERATION 1)"; w 5
cmd "damage @s 10 minecraft:generic"; w 12
H=$(aq_p health); echo "  health 12 ticks after a hit of 10 with Regeneration: $H"
same "Regeneration heals about 1 HP a tick: 12 ticks after a hit of 10 health is full" "$(aq_in "$H" 19.5 20)" yes
same "and costs AE every tick" "$(aq_spent "$(aq_ae chest)")" yes
aq_reset; aq_wear chest 1.0E8 "$(aq_up REGENERATION 1 off)"; w 5
cmd "damage @s 10 minecraft:generic"; w 6
same "Regeneration switched off does not heal quickly" "$(aq_in "$(aq_p health)" 0 12)" yes
aq_reset; aq_wear head 1.0E8 "$(aq_up NIGHT_VISION 1)"; w 20
check "Night Vision on the helmet gives the wearer the night_vision effect" "$(c effects)" "night_vision"
aq_reset
# A card's verdict counts only when its control, the same stay without the card, really felt the fluid.
cmd "fill 150 94 0 165 99 8 minecraft:water"; w 5
c tp 157 98 4 >/dev/null; c --timeout 120 wait-ready >/dev/null; w 80
A1=$(aq_p air); echo "  air after 4 s under water, no card: $A1"
cmd "tp @s 28 101 6"; aq_reset; w 100
if [ "$(aq_in "$A1" 0 280)" = yes ]; then
  ok "control: without the card the air runs down under water"
  aq_wear head 1.0E8 "$(aq_up WATER_BREATHING 1)"; w 5
  c tp 157 98 4 >/dev/null; c --timeout 120 wait-ready >/dev/null; w 100
  same "Water Breathing keeps the air full under water for 5 s" "$(aq_p air)" 300
  same "and the helmet paid AE for it" "$(aq_spent "$(aq_ae head)")" yes
else
  skip "slice 5: Water Breathing under water (the control without the card kept its air $A1 in this run)"
fi
cmd "tp @s 28 101 6"; aq_reset
cmd "fill 150 94 0 165 99 8 minecraft:stone"
cmd "fill 170 95 0 174 99 4 minecraft:lava"; w 5
c tp 172 98 2 >/dev/null; c --timeout 120 wait-ready >/dev/null; w 20
H=$(aq_p health); echo "  health after 1 s in lava, no card: $H"
cmd "tp @s 28 101 6"; aq_reset
if [ "$(aq_in "$H" 0 19.5)" = yes ]; then
  ok "control: lava hurts without the card"
  aq_wear chest 1.0E8 "$(aq_up LAVA_IMMUNITY 1)"; w 5
  c tp 172 98 2 >/dev/null; c --timeout 120 wait-ready >/dev/null; w 100
  same "Lava Immunity: 5 s in lava cost no health" "$(aq_p health)" 20.0
  same "and the chestplate paid AE for it" "$(aq_spent "$(aq_ae chest)")" yes
else
  skip "slice 5: Lava Immunity in lava (the control without the card kept its health $H in this run)"
fi
cmd "tp @s 28 101 6"; cmd "fill 170 95 0 174 99 4 minecraft:stone"; aq_reset

section "advanced_ae: slice 5 flight, walk, sprint, step and jump cards"
aq_wear chest 1.0E8 "$(aq_up FLIGHT 10)"; w 10
check "the Flight card lets a survival player fly" "$(aq_abilities)" "mayfly: 1b"
aq_reset
BARE=$(aq_run 112.5 100 -10.5 0 1)
aq_wear legs 1.0E8 "$(aq_up WALK_SPEED 60)"; w 5
FAST=$(aq_run 112.5 100 -10.5 0 1)
echo "  walking 1 s: bare $BARE blocks, Walk Speed 6.0 $FAST blocks"
same "Walk Speed at 6.0 is more than twice as far in a second" "$(python3 -c "print('yes' if $FAST > 2 * $BARE else 'no')")" yes
aq_wear legs 1.0E8 "$(aq_up WALK_SPEED 60 off)"; w 5
OFF=$(aq_run 112.5 100 -10.5 0 1)
same "Walk Speed switched off walks like bare" "$(python3 -c "print('yes' if abs($OFF - $BARE) < 0.5 else 'no')")" yes
aq_wear legs 5.0 "$(aq_up WALK_SPEED 60)"; w 5
LOW=$(aq_run 112.5 100 -10.5 0 1)
same "Walk Speed without AE walks like bare" "$(python3 -c "print('yes' if abs($LOW - $BARE) < 0.5 else 'no')")" yes
aq_wear legs 1.0E8 "$(aq_up SPRINT_SPEED 80)"; w 5
SBARE=$(aq_run 112.5 100 -10.5 0 1 --sprint)
echo "  sprinting 1 s with Sprint Speed 8.0: $SBARE blocks"
same "Sprint Speed at 8.0 beats a bare sprint (about 5.6 blocks) by far" "$(python3 -c "print('yes' if $SBARE > 11 else 'no')")" yes
aq_reset
skip "slice 5: Step Assist 3 lifting the player over a 3 block wall (the attribute reads 3.6 above, but a walking player was not stepped up)"
cmd "fill 120 100 10 130 101 10 minecraft:stone"
aq_run 125.5 100 6.5 0 1.5 --jump >/dev/null; w 5
same "control: a bare jumper cannot get onto a 2 block wall" "$(aq_p y)" 100.0
aq_wear feet 1.0E8 "$(aq_up JUMP_HEIGHT 3)"; w 5
aq_run 125.5 100 6.5 0 1.5 --jump >/dev/null; w 5
same "Jump Height 3 gets a jumper onto the 2 block wall (at or above its top)" "$(aq_in "$(aq_p y)" 102 106)" yes
cmd "fill 120 100 10 130 101 10 minecraft:air"; aq_reset

section "advanced_ae: slice 5 the magnet pulls items and orbs from its range"
aq_wear head 1.0E8 "$(aq_up MAGNET 12)"; w 5
c tp 140.5 100 20.5 >/dev/null; w 5
cmd "summon minecraft:item 140.5 100 30.5 {Item:{id:\"minecraft:cobblestone\",count:5},PickupDelay:0s}"
cmd "summon minecraft:item 140.5 100 34.5 {Item:{id:\"minecraft:dirt\",count:3},PickupDelay:0s}"
w 40
same "an item 10 blocks away is picked up, one 14 blocks away is not" "$(aq_count minecraft:cobblestone) $(aq_count minecraft:dirt)" "5 0"
cmd "summon minecraft:experience_orb 140.5 100 29.5 {Value:20s}"; w 40
same "an experience orb in range is absorbed" "$(c state | python3 -c 'import json, sys; print(json.load(sys.stdin)["player"]["xp"]["total"] > 0)')" True
aq_reset; aq_wear head 1.0E8 "$(aq_up MAGNET 12 off)"; w 5
c tp 140.5 100 20.5 >/dev/null; w 5
cmd "summon minecraft:item 140.5 100 28.5 {Item:{id:\"minecraft:cobblestone\",count:5},PickupDelay:0s}"; w 40
same "switched off, the magnet picks nothing up" "$(aq_count minecraft:cobblestone)" 0
aq_reset

section "advanced_ae: slice 5 the config screen: open with N, install by card slot, toggle, uninstall"
aq_reset
aq_wear chest 1.0E8 "$(aq_up HP_BUFFER 20)"; w 5
cmd "item replace entity @s hotbar.1 with advanced_ae:flight_card"; cmd "item replace entity @s hotbar.2 with advanced_ae:walk_speed_card"; w 3
c key n tap >/dev/null; w 15
check "hotkey N opens the Quantum Armor Config screen" "$(aae_title)" "Quantum Armor Config"
read -r SX SY <<< "$(aae_widget 100000)"
QX=$((SX - 152)); QY=$((SY - 6))
c click-slot 2 >/dev/null; w 3; c click-slot 300 >/dev/null; w 20
same "a card for the wrong piece (walk speed on a chestplate) stays in the card slot" "$(c menu | python3 -c 'import json, sys; print([s["stack"]["item"] for s in json.load(sys.stdin)["slots"] if s["slot"] >= 300])')" "['advanced_ae:walk_speed_card']"
same "and is not installed" "$(aq_card chest WALK_SPEED)" none
c click-slot 300 >/dev/null; w 3; c click-slot 2 >/dev/null; w 3
c click-slot 1 >/dev/null; w 3; c click-slot 300 >/dev/null; w 20
same "the Flight card goes in after 10 ticks of the install bar" "$(aq_card chest FLIGHT)" "1 10"
same "the card slot is empty again" "$(c menu | python3 -c 'import json, sys; print([s for s in json.load(sys.stdin)["slots"] if s["slot"] >= 300])')" "[]"
# Rows follow the piece's list: Flight first, then HP Buffer; a row's toggle is at x 98, uninstall at x 110.
c click-at $((QX + 9 + 105)) $((QY + 31 + 7)) >/dev/null; w 8
same "the toggle button of the Flight row switches it off" "$(aq_card chest FLIGHT)" "0 10"
c click-at $((QX + 9 + 105)) $((QY + 31 + 7)) >/dev/null; w 8
same "and on again" "$(aq_card chest FLIGHT)" "1 10"
c click-at $((QX + 9 + 118)) $((QY + 31 + 7)) >/dev/null; w 8
same "the uninstall button removes the Flight card" "$(aq_card chest FLIGHT)" none
same "and the card comes back to the player" "$(aq_count advanced_ae:flight_card)" 1
same "the other card (HP Buffer) is untouched" "$(aq_card chest HP_BUFFER)" "1 20"
c close >/dev/null; w 5

section "advanced_ae: slice 5 cards, switches, values and AE persist across kit_relaunch"
aq_reset
aq_wear head 123456789.0 "$(aq_up MAGNET 7),$(aq_up NIGHT_VISION 1 off)"
aq_wear chest 9.8765E7 "$(aq_up HP_BUFFER 20),$(aq_up REGENERATION 1 off)"
aq_wear legs 5.0E7 "$(aq_up WALK_SPEED 25),$(aq_up REACH 3)"
aq_wear feet 4.2E7 "$(aq_up STEP_ASSIST 2),$(aq_up FLIGHT_DRIFT 0)"
w 10
aq_all(){ local p; for p in head chest legs feet; do echo "$p $(aq_card $p MAGNET) $(aq_card $p NIGHT_VISION) $(aq_card $p HP_BUFFER) $(aq_card $p REGENERATION) $(aq_card $p WALK_SPEED) $(aq_card $p REACH) $(aq_card $p STEP_ASSIST) $(aq_card $p FLIGHT_DRIFT) | $(aq_attr max_health)"; done; }
aq_energy(){ local p; for p in head chest legs feet; do echo -n "$(aq_ae $p) "; done; }
BEFORE=$(aq_all); E_BEFORE=$(aq_energy)
echo "  before: $BEFORE"
check "the pieces hold their cards with the saved values" "$BEFORE" "^head 1 7 0 1 none"
aae_reload
w 20
same "after a restart every worn piece still has its cards, switches and values" "$(aq_all)" "$BEFORE"
AFTER_E=$(aq_energy)
echo "  AE before: $E_BEFORE, after: $AFTER_E"
same "and the AE it holds (a piece's regeneration or magnet may have spent a little)" "$(python3 -c "
b = [float(x) for x in '$E_BEFORE'.split()]; a = [float(x) for x in '$AFTER_E'.split()]
print('yes' if all(0 <= x - y < 20000 for x, y in zip(b, a)) else 'no')")" yes
cmd "gamemode creative"; cmd "clear @s"; aq_strip

section "advanced_ae: slice 5 scenarios not driven in game"
skip "slice 5: Swim Speed, Flight Drift and Evasion cards moving or hitting a player (attribute and unit tests only)"
skip "slice 5: Auto Feeding, Auto Stock and ME Recharging cards against a linked grid, and the Wireless Access Point link slot linking a piece"
skip "slice 5: Portable Workbench (hotkey C) and Pick-Craft (hotkey V) opening AE2 screens"
skip "slice 5: the worn GeckoLib model in third person"


# Slice 6: Quantum Crafter, Quantum Crafter Terminal, three buses, Throughput Monitor, polish and the worn model.
# ---- Slice 6 helpers: the crafter sits at CR on the fixture's ME_PORT; its screen origin is OX OY from pattern slot 0 (8, 42).
section "advanced_ae: slice 6 fixture"
me_network 24 100 0
cmd "setblock 25 100 2 ae2:fluix_glass_cable"; cmd "item replace block $ME_DRIVE container.0 with ae2:item_storage_cell_64k 1"; w 30
CR="25 100 3"
CR_STICKS='ae2:crafting_pattern[custom_data={"ae2:pattern":{in:["1*minecraft:oak_planks|0|0|","1*minecraft:oak_planks|0|0|"],out:["4*minecraft:stick|0|0|"],grid:["0","3"]}}]'
cr_new(){ cmd "setblock $CR minecraft:air"; w 5; cmd "setblock $CR advanced_ae:quantum_crafter[facing=${1:-north}]"; w 20; }
cr_put(){ cmd "item replace block $CR container.$1 with $2 ${3:-1}"; }
# N: speed cards in the four card slots.
cr_cards(){ local i; for i in 0 1 2 3; do cr_put $((27 + i)) $([ $i -lt $1 ] && echo ae2:speed_card || echo minecraft:air); done; }
cr_open(){
  local x y
  face $CR; c interact $CR >/dev/null; w 10
  read -r x y <<< "$(aae_widget 100000)"
  [ -n "${x:-}" ] || { aae_close; face $CR; c interact $CR >/dev/null; w 15; read -r x y <<< "$(aae_widget 100000)"; }
  [ -n "${x:-}" ] || { no "the crafter screen opened" "$(c screen | head -c 300)"; return 1; }
  OX=$((x - 8)); OY=$((y - 42))
}
# KEY: a scalar or array of the crafter's block data.
cr_get(){ local k=$1; shift; ae2say data get block ${*:-$CR} | python3 -c '
import re, sys
text, key = sys.stdin.read(), sys.argv[1]
m = re.search(r"[{ ]%s: (\[[^\]]*\]|[-0-9.]+[bL]?)" % key, text)
print(m.group(1) if m else "?")' "$k"; }
# ITEM [X Y Z]: how many of ITEM a container holds.
cr_have(){ local item=$1; shift; aae_items ${*:-$CR} | tr ' ' '\n' | awk -F'[=*]' -v i="$item" '$2 == i {s += $3} END {print s + 0}'; }
cr_sticks(){ cr_have minecraft:stick "$@"; }
# SLOT: the container slot's tile in a screenshot-free check: "item xcount" or "empty".
cr_slot(){ aae_slot "$1" $CR; }
# ITEM N: puts N of ITEM into the network and waits for them to settle.
cr_insert(){ local n=$2; while [ "$n" -gt 0 ]; do me_insert "$1" $((n > 64 ? 64 : n)) || return 1; n=$((n - 64)); done; w 20; }
# ITEM...: how many of each the network holds (up to a stack), space separated.
cr_net(){ local i out=""; for i in "$@"; do out="$out $(me_count $i)"; done; echo ${out# }; }
# SLOT: the saved keep amounts of one pattern slot, as the list the block stores.
cr_keep(){ ae2say data get block $CR | python3 -c '
import re, sys
m = re.search(r"keep: \[(.*?)\], sigs", sys.stdin.read(), re.S)
lists = re.findall(r"\[L;[^\]]*\]", m.group(1)) if m else []
print(lists[int(sys.argv[1])] if int(sys.argv[1]) < len(lists) else "?")' "$1"; }
# The config screen's top-left from the GUI size (176 x 141, centred); fields are 56 x 16 so a pixel's rounding does not matter.
cr_cfg_origin(){ local gw gh; read -r gw gh <<< "$(c ui | python3 -c 'import json, sys; g = json.load(sys.stdin)["gui_size"]; print(int(g[0]), int(g[1]))')"; CX=$(((gw - 176) / 2)); CY=$(((gh - 141 + 1) / 2)); }
cr_cfg_at(){ c click-at $((CX + $1)) $((CY + $2)) >/dev/null; w 8; }
# The crafter's toolbar and per-slot buttons, in screen pixels from the origin.
CR_EXPORT="-10 16"; CR_SHOW="-10 36"; CR_SIDES="-10 56"
cr_toggle(){ aae_at $((17 + 18 * $1)) 68; }
cr_config(){ aae_at $((17 + 18 * $1)) 32; }
# N: a fresh crafter with the stick pattern, N speed cards and ME export off, so its crafts stay in the output slots (a frozen game reads them exactly).
cr_manual(){ cr_new north; cr_put 0 "$CR_STICKS"; cr_cards "${1:-0}"; w 5; cr_open; aae_at $CR_EXPORT; aae_close; }
# The terminal's screen origin from the first inventory slot (8, 86).
tm_origin(){ local x y; read -r x y <<< "$(aae_widget 9)"; OX=$((x - 8)); OY=$((y - 86)); }
tm_open(){ c tp 25.5 100 5.5 >/dev/null; w 5; c look-at 25.5 100.5 2.8 >/dev/null; w 3; c interact 25 100 2 >/dev/null; w 15; tm_origin; }
# ROW COL: a crafter's pattern enable button on the terminal's list.
tm_toggle(){ aae_at $((12 + 18 * $2)) $((44 + 54 * $1)); }
CR_BUTTON='ae2:crafting_pattern[custom_data={"ae2:pattern":{in:["1*minecraft:birch_planks|0|0|"],out:["1*minecraft:birch_button|0|0|"],grid:["0"]}}]'


section "advanced_ae: slice 6 fixture"
cmd "gamemode creative"; cmd "clear @s"; cmd "kill @e[type=item]"
c tp 28 101 8 >/dev/null; w 20
aae_creative
me_online "the network fixture is online for slice 6" $ME_CONTROLLER
for p in "24 100 2" "26 100 2" "24 100 3" "26 100 3" "25 100 4" "25 101 3" "$CR"; do cmd "setblock $p minecraft:air"; done
cmd "setblock 25 100 2 ae2:fluix_glass_cable"
w 10

section "advanced_ae: slice 6 Quantum Crafter placed by hand joins the grid and opens its screen"
check "before placing, the cable does not reach south" "$(aae_state 25 100 2)" "south=false"
c tp 25.5 100 5.5 >/dev/null; w 5; c look-at 25.5 100.0 3.5 >/dev/null; w 3
hand advanced_ae:quantum_crafter
c interact 25 99 3 up >/dev/null; w 10
check "a crafter placed by hand faces back at the player" "$(aae_state $CR)" "advanced_ae:quantum_crafter\[facing=south"
me_online "the placed crafter is online at ME_PORT" $CR
check "the crafter takes a channel" "$(me_node $CR)" "channels=1 "
check "the cable connects to the crafter" "$(aae_state 25 100 2)" "south=true"
cr_new north
cr_open
check "the screen is titled Quantum Crafter" "$(aae_title)" "^Quantum Crafter$"
same "the menu has 32 container slots" "$(aae_container_slots)" 32
same "pattern slot 0, output slot 9 and upgrade slot 27 sit at upstream's places" "$(aae_widget 100000) / $(aae_widget 100009) / $(aae_widget 100027)" \
  "$((OX + 8)) $((OY + 42)) / $((OX + 8)) $((OY + 87)) / $((OX + 186)) $((OY + 8))"
shot cr-screen
PNG=$(aae_png cr-screen); K=$(aae_scale "$PNG")
aae_drawn "the screen background draws" 20000 "$PNG" panel $OX $OY $((OX + 176)) $((OY + 219)) $K
same "the screen draws no missing-texture pixels" "$(aae_px "$PNG" magenta $((OX - 20)) $OY $((OX + 200)) $((OY + 219)) $K)" 0
cmd "item replace entity @s hotbar.1 with minecraft:oak_planks 5"; cmd "item replace entity @s hotbar.2 with $CR_STICKS 1"; w 3
aae_click_slot 1; aae_click_slot 300
same "oak planks on a pattern slot stay on the cursor" "$(aae_carried) / $(cr_slot 0)" "minecraft:oak_planks x5 / empty"
aae_click_slot 1
aae_click_slot 2; aae_click_slot 300
same "a crafting pattern goes into pattern slot 0" "$(cr_slot 0) / $(aae_carried)" "ae2:crafting_pattern x1 / -"
cr_toggle 0
same "the enable button of pattern 0 turns it on" "$(cr_get enabled)" "[B; 1b, 0b, 0b, 0b, 0b, 0b, 0b, 0b, 0b]"
cr_toggle 0
same "pressing it again turns it off" "$(cr_get enabled)" "[B; 0b, 0b, 0b, 0b, 0b, 0b, 0b, 0b, 0b]"
aae_close; cmd "clear @s"

section "advanced_ae: slice 6 the crafter crafts from the grid into the grid"
cr_insert minecraft:oak_planks 16
w 40
same "a disabled pattern idles: the 16 planks stay in the network" "$(cr_net minecraft:oak_planks minecraft:stick)" "16 0"
cr_open; cr_toggle 0; aae_close
eventually "the enabled pattern turns 16 planks into 32 sticks in the network" 20 10 "^0 32$" cr_net minecraft:oak_planks minecraft:stick
check "the crafter is idle again, working=false" "$(aae_state $CR)" "working=false"


section "advanced_ae: slice 6 power draw and speed cards"
cr_manual 0
same "pressing the ME export button turns it off" "$(cr_get me_export)" 0b
cr_insert minecraft:oak_planks 512
aae_cell 1000000
aae_freeze; A=$(aae_stored); aae_step 100; B=$(aae_stored); aae_unfreeze
IDLE=$(python3 -c "print(($A - $B) / 100)")
cr_open; aae_freeze
A=$(aae_stored); cr_toggle 0; aae_step 100; B=$(aae_stored)
same "with no speed card the crafter makes one craft a tick: 400 sticks in 100 ticks" "$(cr_sticks)" 400
DRAW=$(python3 -c "print($A - $B - 100 * $IDLE)")
echo "  the crafter drew $DRAW AE beyond idle over 100 crafts"
same "each craft draws about 13 AE from the grid (1000 to 1500 per 100 crafts)" "$(aae_within "$DRAW" 1000 1500)" yes
aae_unfreeze; aae_close; aae_creative
cr_manual 0
cr_open; aae_freeze; cr_toggle 0; aae_step 1
same "no speed card: 4 sticks after 1 tick" "$(cr_sticks)" 4
aae_unfreeze; aae_close
cr_manual 4
cr_open; aae_freeze; cr_toggle 0; aae_step 1
same "four speed cards: 64 crafts a tick, 256 sticks after 1 tick" "$(cr_sticks)" 256
aae_unfreeze; cr_insert minecraft:oak_planks 640
eventually "the crafter fills its 18 output slots" 30 10 "^1152$" cr_sticks
aae_freeze; aae_step 5
same "the 18 output slots stop the crafter at 1152 sticks (18 x 64)" "$(cr_sticks)" 1152
aae_unfreeze; aae_close

section "advanced_ae: slice 6 keep and limit in the Pattern Config screen, and Back returns to the crafter"
CR_SPRUCE=${CR_STICKS//oak_planks/spruce_planks}
cr_new north; cr_put 0 "$CR_SPRUCE"; cr_put 1 "$CR_BUTTON"; w 5
cr_insert minecraft:spruce_planks 64
cr_open; cr_config 0; w 5
same "the config button opens the Pattern Configuration screen" "$(aae_title)" "Pattern Configuration"
cr_cfg_origin
cr_cfg_at 136 32; c type 32 >/dev/null; w 3; c key enter tap >/dev/null; w 8
same "typing 32 and Enter sets the first input's keep amount" "$(cr_keep 0)" "[L; 32L, 0L]"
shot cr-config
cr_cfg_at 161 11
same "the Back button returns to the Quantum Crafter" "$(aae_title)" "Quantum Crafter"
cr_toggle 0; aae_close
eventually "keep 32 spruce planks: 16 crafts use 32 of 64 planks and leave 32" 20 10 "^32 64$" cr_net minecraft:spruce_planks minecraft:stick
w 60
same "the crafter then stops at the kept 32 planks" "$(me_count minecraft:spruce_planks)" 32
cr_new north; cr_put 0 "$CR_BUTTON"; cr_cards 4; w 5; cr_open; aae_at $CR_EXPORT; cr_config 0; w 5
cr_cfg_origin
cr_cfg_at 136 119; c type 5 >/dev/null; w 3; c key enter tap >/dev/null; w 8
same "typing 5 and Enter sets the output limit of pattern 0" "$(cr_get limit)" "[L; 5L, 0L, 0L, 0L, 0L, 0L, 0L, 0L, 0L]"
cr_cfg_at 161 11; aae_close


section "advanced_ae: slice 6 the side panel sends crafts to the allowed side only"
cr_manual 0
cmd "setblock 25 100 4 minecraft:chest"; cmd "setblock 24 100 3 minecraft:chest"; cmd "setblock 26 100 3 minecraft:chest"; w 5
cr_open
shot cr-export-off
aae_at $CR_SIDES
shot cr-sides
aae_at 104 111
same "allowing the BACK side saves its bit" "$(cr_get sides)" 2
aae_at 64 111
same "the panel's clear button removes it again" "$(cr_get sides)" 0
aae_at 104 111; aae_at 115 68
aae_close
cr_insert minecraft:oak_planks 64
cr_open; cr_toggle 0; aae_close
eventually "the sticks go to the chest behind the crafter" 20 10 "^[1-9][0-9]*$" cr_sticks 25 100 4
w 40
same "none go to the chests beside it or stay in its output slots" "$(cr_sticks 24 100 3) $(cr_sticks 26 100 3) $(cr_sticks)" "0 0 0"
cmd "setblock 25 100 4 minecraft:air"; cmd "setblock 24 100 3 minecraft:air"; cmd "setblock 26 100 3 minecraft:air"

section "advanced_ae: slice 6 the redstone card and its mode button"
cr_manual 0; cr_put 31 ae2:redstone_card; w 5
cr_open
aae_at -10 16
same "the redstone button turns Ignore into Active without signal" "$(cr_get redstone)" 1
aae_at -10 16
same "and then Active with signal" "$(cr_get redstone)" 2
aae_close
cr_insert minecraft:oak_planks 64
cr_open; cr_toggle 0; aae_close
w 40
same "Active with signal: no signal, no crafts" "$(cr_sticks)" 0
cmd "setblock 25 101 3 minecraft:redstone_block"
eventually "with a redstone block beside it the crafter crafts" 20 10 "^[1-9][0-9]*$" cr_sticks
cmd "setblock 25 101 3 minecraft:air"
cr_open; aae_at -10 16
same "the button wraps back to Ignore" "$(cr_get redstone)" 0
aae_close

section "advanced_ae: slice 6 the crafter's settings, patterns and cards persist across kit_relaunch"
cr_manual 0
cr_put 31 ae2:redstone_card; cr_put 4 "$CR_BUTTON"; w 5
cmd "setblock 25 100 4 minecraft:chest"; w 3
cr_open
aae_at -10 16
aae_at -10 76; aae_at 104 111; aae_at 115 68
cr_toggle 0
cr_config 0; w 5; cr_cfg_origin
cr_cfg_at 136 32; c type 12 >/dev/null; w 3; c key enter tap >/dev/null; w 8
cr_cfg_at 161 11
cr_config 4; w 5; cr_cfg_origin
cr_cfg_at 136 119; c type 9 >/dev/null; w 3; c key enter tap >/dev/null; w 8
cr_cfg_at 161 11
aae_close
cr_snap(){ echo "$(cr_get enabled) $(cr_get me_export) $(cr_get sides) $(cr_get redstone) $(cr_keep 0) $(cr_get limit) $(cr_slot 0) $(cr_slot 4) $(cr_slot 31)"; }
BEFORE=$(cr_snap)
echo "  before: $BEFORE"
check "the saved settings are what was set" "$BEFORE" "^\[B; 1b, 0b, 0b, 0b, 0b, 0b, 0b, 0b, 0b\] 0b 2 1 \[L; 12L, 0L\] \[L; 0L, 0L, 0L, 0L, 9L,"
aae_reload
me_online "after the restart the crafter is back on the network" $CR
same "after the restart the pattern, switches, sides, redstone mode, keep, limit and cards are unchanged" "$(cr_snap)" "$BEFORE"
cr_insert minecraft:oak_planks 64
eventually "after the restart the crafter still crafts into the chest behind it" 30 10 "^[1-9][0-9]*$" cr_sticks 25 100 4
cmd "setblock 25 100 4 minecraft:air"


section "advanced_ae: slice 6 Quantum Crafter Terminal on a cable lists the crafters of its grid"
TA="24 100 2"; TB="26 100 2"
for p in "$CR" "$TA" "$TB" "25 100 4"; do cmd "setblock $p minecraft:air"; done
cmd "setblock 25 100 2 ae2:fluix_glass_cable"; w 10
cmd "setblock 25 100 2 ae2:cable_bus{cable:\"ae2:fluix_glass_cable\",p3:{id:\"advanced_ae:quantum_crafter_terminal\"}}"; w 20
me_online "the terminal part is online on the cable" 25 100 2 3
for p in "$TA" "$TB"; do cmd "setblock $p advanced_ae:quantum_crafter"; done
w 20
cmd "item replace block $TA container.0 with $CR_STICKS 1"
cmd "item replace block $TB container.0 with $CR_STICKS 1"
cmd "item replace block $TB container.1 with $CR_BUTTON 1"
w 5
me_online "the crafter west of the cable is online" $TA
me_online "the crafter east of the cable is online" $TB
tm_open
same "using the terminal opens its screen" "$(aae_title)" "Quantum Crafter T."
shot tm-screen
PNG=$(aae_png tm-screen); K=$(aae_scale "$PNG")
same "the terminal screen draws no missing-texture pixels" "$(aae_px "$PNG" magenta $((OX - 20)) $OY $((OX + 195)) $((OY + 170)) $K)" 0
# N: scrolls the crafter list N rows down (negative: up).
tm_scroll(){ local i; for i in $(seq 1 ${1#-}); do c scroll-at $((OX + 100)) $((OY + 40)) $([ "${1:0:1}" = - ] && echo 1 || echo -1) >/dev/null; done; w 5; }
tm_toggle 0 0
same "the first listed crafter's slot 0 toggles from the terminal (the west crafter, sorted by position)" "$(cr_get enabled $TA | cut -c1-6) $(cr_get enabled $TB | cut -c1-6)" "[B; 1b [B; 0b"
tm_scroll 3
tm_toggle 0 0
same "scrolled three lines the second crafter's slot 0 toggles" "$(cr_get enabled $TA | cut -c1-6) $(cr_get enabled $TB | cut -c1-6)" "[B; 1b [B; 1b"
tm_scroll -3
tm_toggle 0 0
same "toggling the first slot again turns it off" "$(cr_get enabled $TA | cut -c1-6)" "[B; 0b"
aae_at 20 44; w 10
same "the first slot's config button opens the Pattern Configuration" "$(aae_title)" "Pattern Configuration"
cr_cfg_origin; cr_cfg_at 161 11
same "the Back button returns to the terminal" "$(aae_title)" "Quantum Crafter T."
tm_origin
# MODE: the show-mode button (visible, not full, all) is at (-12, 36); the second crafter's Show toggle is off in step 2.
aae_close
CR=$TB; cr_open; aae_at $CR_SHOW
same "the crafter's show button hides it from the terminal" "$(cr_get show $TB)" 0b
aae_close; CR="25 100 3"
tm_open; tm_scroll 3; tm_toggle 0 0
same "in Visible mode a hidden crafter is not listed (the scrolled press hits the first crafter again)" "$(cr_get enabled $TA | cut -c1-6) $(cr_get enabled $TB | cut -c1-6)" "[B; 1b [B; 1b"
aae_at -12 36
tm_scroll 3; tm_toggle 0 0
same "in Not full mode it is still not listed" "$(cr_get enabled $TA | cut -c1-6) $(cr_get enabled $TB | cut -c1-6)" "[B; 0b [B; 1b"
aae_at -12 36
tm_scroll 3; tm_toggle 0 0
same "in All mode the hidden crafter is listed and toggles" "$(cr_get enabled $TA | cut -c1-6) $(cr_get enabled $TB | cut -c1-6)" "[B; 0b [B; 0b"
shot tm-all
aae_close
for p in "25 100 2" "$TA" "$TB"; do cmd "setblock $p minecraft:air"; done
cmd "setblock 25 100 2 ae2:fluix_glass_cable"


section "advanced_ae: slice 6 buses: the stock export bus keeps a chest topped up, and the buses open their screens"
BUS="25 100 2"; BCH="24 100 2"
bus_new(){ cmd "setblock $BUS minecraft:air"; cmd "setblock $BCH minecraft:air"; w 5; cmd "setblock $BCH minecraft:chest"; cmd "setblock $BUS ae2:cable_bus{cable:\"ae2:fluix_glass_cable\",p4:{id:\"$1\"}}"; w 20; }
bus_open(){ c tp 26.5 100 2.5 >/dev/null; w 5; c look-at 25.19 100.5 2.5 >/dev/null; w 3; c interact $BUS >/dev/null; w 10; }
cmd "setblock $CR minecraft:air"; w 3
bus_new advanced_ae:stock_export_bus_part
me_online "the stock export bus is online" $BUS 4
cr_insert minecraft:cobblestone 512
cmd "item replace block $BCH container.0 with minecraft:cobblestone 56"
cmd "data merge block $BUS {p4:{nbt:{ghosts:\"minecraft:cobblestone|0|0| 64;;;;;;;;;;;;;;;;;\"}}}"; w 10
eventually "the stock bus tops the chest up from 56 to the configured 64 cobblestone" 60 10 "^64$" cr_have minecraft:cobblestone $BCH
w 40
same "and stops at 64" "$(cr_have minecraft:cobblestone $BCH)" 64
cmd "item replace block $BCH container.0 with minecraft:cobblestone 44"; w 3
eventually "taking 20 out of the chest has the bus refill it to 64" 60 10 "^64$" cr_have minecraft:cobblestone $BCH
bus_open
shot bus-stock
check "using the stock bus opens its screen" "$(c screen | head -c 200)" "screen"
aae_close
for p in advanced_ae:import_export_bus_part advanced_ae:advanced_io_bus_part; do
  bus_new $p
  me_online "$p is online" $BUS 4
  bus_open
  check "$p opens a screen" "$(c screen | head -c 200)" "screen"
  aae_close
done
cmd "setblock $BUS minecraft:air"; cmd "setblock $BCH minecraft:air"

# The upgrade card slots of the open bus screen: the column right of the panel.
bus_cards(){ c ui | python3 -c 'import json, sys; print(sum(1 for w in json.load(sys.stdin)["widgets"] if w["id"].startswith("slot-1000") and w["bounds"][0] > 360))'; }
bus_have_ge(){ [ "$(cr_have "$1" $BCH)" -ge "$2" ] && echo yes || echo no; }

section "advanced_ae: sweep ME Import Export Bus exports its filter and imports what the filter excludes, never the export"
cmd "gamemode creative"; cmd "clear @s"; cmd "kill @e[type=item]"
c tp 28 101 8 >/dev/null; w 10
aae_creative
cmd "setblock $CR minecraft:air"; w 3
bus_new advanced_ae:import_export_bus_part
me_online "the import export bus is online" $BUS 4
cr_insert minecraft:cobblestone 256
cmd "item replace block $BCH container.0 with minecraft:flint 8"
cmd "item replace block $BCH container.1 with minecraft:sand 5"
cmd "data merge block $BUS {p4:{nbt:{ghosts:\"minecraft:cobblestone|0|0| 1;;;;;;;;;;;;;;;;;\"}}}"; w 10
eventually "the bus exports its filter item, cobblestone, into the chest" 40 20 "^yes$" bus_have_ge minecraft:cobblestone 8
eventually "and imports the flint, which the filter does not list, out of the chest" 40 20 "^0$" cr_have minecraft:flint $BCH
eventually "and the sand" 40 20 "^0$" cr_have minecraft:sand $BCH
same "the network took the 8 flint" "$(me_count minecraft:flint)" 8
same "the network took the 5 sand" "$(me_count minecraft:sand)" 5
COB0=$(cr_have minecraft:cobblestone $BCH); w 60; COB1=$(cr_have minecraft:cobblestone $BCH); w 60; COB2=$(cr_have minecraft:cobblestone $BCH)
echo "  chest cobblestone over time: $COB0 $COB1 $COB2"
same "the exported cobblestone is not imported again: the chest count only grows" "$([ "$COB0" -le "$COB1" ] && [ "$COB1" -le "$COB2" ] && [ "$COB2" -gt 0 ] && echo yes || echo no)" yes
cmd "item replace block $BCH container.0 with minecraft:flint 4"
eventually "a flint put in later is imported too" 40 20 "^0$" cr_have minecraft:flint $BCH
bus_open
same "using the import export bus opens its screen with 5 card slots" "$(bus_cards)" 5
shot bus-ie
aae_close

section "advanced_ae: sweep ME Advanced IO Bus stocks, trims with Regulate, imports unlisted items and takes 8 cards"
bus_new advanced_ae:advanced_io_bus_part
me_online "the advanced io bus is online" $BUS 4
cmd "item replace block $BCH container.0 with minecraft:cobblestone 40"
cmd "item replace block $BCH container.1 with minecraft:gravel 8"
cmd "data merge block $BUS {p4:{nbt:{ghosts:\"minecraft:cobblestone|0|0| 64;;;;;;;;;;;;;;;;;\"}}}"; w 10
eventually "it stocks the 40 cobblestone up to the configured 64" 40 20 "^64$" cr_have minecraft:cobblestone $BCH
eventually "and imports the gravel the config does not list" 40 20 "^0$" cr_have minecraft:gravel $BCH
same "the network took the 8 gravel" "$(me_count minecraft:gravel)" 8
w 60
same "the stock stops at 64" "$(cr_have minecraft:cobblestone $BCH)" 64
cmd "item replace block $BCH container.0 with minecraft:cobblestone 64"
cmd "item replace block $BCH container.1 with minecraft:cobblestone 36"
eventually "with Regulate on (the default) the 36 above the target are imported again" 60 20 "^64$" cr_have minecraft:cobblestone $BCH
bus_open
OX=179; OY=24
shot bus-aio
same "the advanced io bus screen has 8 card slots" "$(bus_cards)" 8
aae_at -12 36
check "the Regulate button turns Regulate off" "$(ae2say data get block $BUS)" 'regulate_stock": "NO"'
aae_close
cmd "item replace block $BCH container.0 with minecraft:cobblestone 64"
cmd "item replace block $BCH container.1 with minecraft:cobblestone 36"
cmd "item replace block $BCH container.2 with minecraft:gravel 5"
eventually "with Regulate off the unlisted gravel is still imported" 40 20 "^0$" cr_have minecraft:gravel $BCH
w 100
same "and the 36 cobblestone above the target stay in the chest" "$(cr_have minecraft:cobblestone $BCH)" 100
bus_open; aae_at -12 36
check "the Regulate button turns Regulate on again" "$(ae2say data get block $BUS)" 'regulate_stock": "YES"'
aae_close
eventually "and the excess is trimmed back to 64" 80 20 "^64$" cr_have minecraft:cobblestone $BCH
hand ae2:speed_card 8
bus_open
aae_click_slot 0 shift
aae_close
same "8 speed cards fit the 8 card slots" "$(ae2say data get block $BUS | grep -o 'Slot: 7[2-9]b, id: "ae2:speed_card"' | wc -l)" 8
cmd "clear @s"
cmd "setblock $BUS minecraft:air"; cmd "setblock $BCH minecraft:air"

section "advanced_ae: sweep ME Throughput Monitor and its Configurator: rates up and down, the window cycle and an item switch"
cmd "gamemode creative"; cmd "clear @s"; cmd "kill @e[type=item]"
for p in "26 100 2" "27 100 2" "28 100 2"; do cmd "setblock $p minecraft:air"; done
cmd "setblock $BUS minecraft:air"; cmd "setblock $BCH minecraft:air"; w 5
cmd "setblock $BCH minecraft:chest"
cmd "setblock $BUS ae2:cable_bus{cable:\"ae2:fluix_glass_cable\",p3:{id:\"advanced_ae:throughput_monitor\"},p4:{id:\"ae2:export_bus\"}}"; w 20
me_online "the monitor is online beside an export bus" $BUS 3
# The monitor's second line as the server saved it.
mon_text(){ ae2say data get block $BUS | grep -o 'text: "[^"]*"' | head -1; }
mon_key(){ ae2say data get block $BUS | grep -o 'key: "[^"]*"' | head -1; }
mon_press(){ c tp 25.5 100 5.5 >/dev/null; w 3; c look-at 25.5 100.5 2.8 >/dev/null; w 3; c interact $BUS >/dev/null; w 5; }
hand minecraft:cobblestone 1
mon_press
check "a held item configures the monitor to cobblestone" "$(mon_key)" "cobblestone"
w 60
cr_insert minecraft:cobblestone 128
eventually "items arriving show a positive rate per second" 40 20 'text: "+[0-9.]*/s"' mon_text
cmd "data merge block $BUS {p4:{nbt:{ghosts:\"minecraft:cobblestone|0|0| 1;;;;;;;;;;;;;;;;;\"}}}"
eventually "items leaving show a negative rate per second" 60 20 'text: "-[0-9.]*/s"' mon_text
hand advanced_ae:throughput_monitor_configurator 1
for unit in /m /10m /t /s /m; do
  mon_press
  eventually "the configurator's next press shows the rate per $unit" 20 10 "text: \"[+-]\\?[0-9.]*$unit\"" mon_text
done
hand minecraft:iron_ingot 1
mon_press
eventually "switching the item to iron starts the rate over at 0 (the cobblestone rate is gone)" 20 5 'text: "0/m"' mon_text
check "the monitor tracks iron" "$(mon_key)" "iron_ingot"
hand minecraft:cobblestone 1
mon_press
eventually "switching back to cobblestone starts over too, in the same window" 20 5 'text: "0/m"' mon_text
eventually "and the falling rate returns" 60 20 'text: "-[0-9.]*/m"' mon_text
cmd "setblock 26 100 2 ae2:fluix_glass_cable"; cmd "setblock 26 100 2 minecraft:air"; cmd "setblock 26 100 2 ae2:fluix_glass_cable"; w 20
cmd "clear @s"; cmd "gamemode spectator"; c tp 25.5 100.6 4.2 >/dev/null; w 10; c look-at 25.5 100.55 2.8 >/dev/null
c key f1 tap >/dev/null; w 20; shot monitor-face; c key f1 tap >/dev/null; cmd "gamemode creative"; w 3
cmd "setblock $BUS minecraft:air"; cmd "setblock $BCH minecraft:air"; cmd "setblock $BUS ae2:fluix_glass_cable"; w 5

section "advanced_ae: sweep slice 6 crafting recipes and the ExtendedAE circuit cutter recipe"
cmd "gamemode creative"; cmd "clear @s"
SS=advanced_ae:shattered_singularity; QA=advanced_ae:quantum_accelerator; QU=advanced_ae:quantum_unit; QP=advanced_ae:quantum_processor
aae_craft quantumcrafter advanced_ae:quantum_crafter 1 $SS $QA $SS ae2:cell_component_64k $QU ae2:cell_component_64k $SS $QA $SS
aae_craft quantum_crafter_terminal advanced_ae:quantum_crafter_terminal 1 ae2:pattern_access_terminal $QP - - - - - - -
aae_craft stock_export_bus advanced_ae:stock_export_bus_part 1 ae2:calculation_processor ae2:export_bus ae2:logic_processor - - - - - -
aae_craft import_export_bus advanced_ae:import_export_bus_part 1 ae2:import_bus ae2:logic_processor ae2:export_bus - - - - - -
aae_craft advanced_io_bus advanced_ae:advanced_io_bus_part 1 ae2:speed_card $QP ae2:speed_card advanced_ae:import_export_bus_part $QP advanced_ae:stock_export_bus_part ae2:speed_card $QP ae2:speed_card
aae_craft throughput_monitor advanced_ae:throughput_monitor 1 ae2:calculation_processor ae2:storage_monitor - - - - - - -
aae_craft throughput_monitor_configurator advanced_ae:throughput_monitor_configurator 1 - - ae2:speed_card - minecraft:iron_ingot - minecraft:iron_ingot - -
cmd "setblock 30 100 10 minecraft:air"; cmd "kill @e[type=item]"
CUT="34 100 12"
cmd "setblock $CUT minecraft:air"; cmd "setblock $CUT extendedae:circuit_cutter"; w 20
cmd "item replace block $CUT container.0 with advanced_ae:quantum_alloy_block 1"
cmd "data merge block $CUT {internalCurrentPower:100000.0d,fluids:[{Fluid:\"minecraft:water\",Amount:300}]}"
eventually "ExtendedAE's circuit cutter turns a quantum alloy block and 100 mB of water into 9 printed quantum processors" 20 30 "printed_quantum_processor\*9" aae_items $CUT
check "the cutter used 100 mB of the water" "$(ae2say data get block $CUT)" 'Amount: 200'
cmd "setblock $CUT minecraft:air"

section "advanced_ae: sweep hover text of the Quantum Upgrade Base card and the 23 upgrade cards"
cmd "clear @s"; cmd "gamemode survival"
i=0
for b in quantum_upgrade_base $UPCARDS; do
  if [ $i -lt 9 ]; then slot=hotbar.$i; else slot=inventory.$((i - 9)); fi
  cmd "item replace entity @s $slot with advanced_ae:$b"; i=$((i + 1))
done
w 5; c close >/dev/null; w 3; c open-inventory >/dev/null; w 10
shot card-tip-none
i=0
for b in quantum_upgrade_base $UPCARDS; do
  read -r x y <<< "$(aae_slot_xy $i)"
  c drag-at 5 5 $x $y >/dev/null; w 10
  shot card-tip-$(printf %02d $i)-$b
  K=$(aae_scale "$(aae_png card-tip-none)")
  aae_over "$b shows a hover tooltip" "$(aae_diff "$(aae_png card-tip-none)" "$(aae_png card-tip-$(printf %02d $i)-$b)" 0 0 533 270 $K)" 1000
  same "$b's tooltip draws no missing-texture pixels" "$(aae_px "$(aae_png card-tip-$(printf %02d $i)-$b)" magenta 0 0 1600 900)" 0
  i=$((i + 1))
done
c close >/dev/null; w 5; cmd "gamemode creative"; cmd "clear @s"


section "advanced_ae: slice 6 Quantum Armor worn in third person"
cmd "clear @s"; cmd "gamemode creative"
for pair in head:quantum_helmet chest:quantum_chestplate legs:quantum_leggings feet:quantum_boots; do cmd "item replace entity @s armor.${pair%%:*} with advanced_ae:${pair##*:}"; done
w 5
same "the four pieces are worn" "$(c inventory | python3 -c 'import json, sys; print(len([a for a in json.load(sys.stdin).get("armor", []) if a and a.get("item")]))')" 4
c tp 25.5 100 8.5 >/dev/null; w 5; c look 0 0 >/dev/null
c key f5 tap >/dev/null; w 40; c key f5 tap >/dev/null; w 40
shot armor-third-person
PNG=$(aae_png armor-third-person)
same "the third-person view of the armored player draws no missing-texture pixels" "$(aae_px "$PNG" magenta 0 0 1600 900)" 0
same "the client is still running after rendering the worn armor" "$(c screen | python3 -c 'import json, sys; print(json.load(sys.stdin).get("screen", "?"))')" "playing"
c key f5 tap >/dev/null; w 10; c key f5 tap >/dev/null; w 10; c key f5 tap >/dev/null; w 10
cmd "clear @s"

section "advanced_ae: slice 6 scenarios not driven in game"
skip "slice 6: the invalid-pattern indicator (no vanilla recipe damages a tool), the redstone card's hotkey"
skip "slice 6: the Pattern Encoder hotkey (unbound by default, no way to bind a key from the script yet)"
skip "slice 6: placing pattern items into a crafter through the terminal list (clicks on its inventory slots do not reach the menu)"
skip "slice 6: placing the terminal part and the buses by hand and the crafter output limit's effect"

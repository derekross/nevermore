#!/bin/bash
# ui.sh list            texts on screen with their centres
# ui.sh tap "Some text" taps the first element whose text contains it
# ui.sh tapx "Text"     taps the first element whose text is exactly it
source "$(dirname "$0")/env.sh"
adb shell uiautomator dump /sdcard/ui.xml >/dev/null 2>&1
out=$(adb shell cat /sdcard/ui.xml | python3 -I -c '
import sys,re
mode=sys.argv[1]; want=sys.argv[2] if len(sys.argv)>2 else ""
for m in re.finditer(r"<node (?:[^>\"]|\"[^\"]*\")*>",sys.stdin.read()):
    n=m.group(0)
    a=re.search(r" text=\"([^\"]*)\"",n); d=re.search(r"content-desc=\"([^\"]*)\"",n)
    t=(a.group(1) if a else "") or (d.group(1) if d else "")
    b=re.search(r"bounds=\"\[(\d+),(\d+)\]\[(\d+),(\d+)\]\"",n)
    if not t or not b: continue
    x=(int(b.group(1))+int(b.group(3)))//2; y=(int(b.group(2))+int(b.group(4)))//2
    if mode=="list": print(f"{x},{y}  {t[:90]}")
    elif (mode=="tap" and want.lower() in t.lower()) or (mode=="tapx" and want==t):
        print(f"{x} {y}"); break
' "$@")
case "$1" in
  list) echo "$out" ;;
  *) [ -z "$out" ] && { echo "not on screen: $2" >&2; exit 1; }; adb shell input tap $out ;;
esac

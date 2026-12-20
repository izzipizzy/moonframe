"""Strict state identification and independent handling of commit and presentation."""
from collections import defaultdict
from pathlib import Path
import re
from itertools import groupby
from statistics import median

SAMPLES = ("batch host launch draw arm selected seq drawable view_ns read_end_ns commit_ns "
           "gpu_ns presented_ns status read_commit_us view_present_us view_commit_us copies "
           "positive_copies first_positive_seq first_positive_ns first_positive_us")
BUFFERS = ("batch host launch seq drawable draw commit_ns gpu_ns callback_ns presented_ns status "
           "word first_row rows")
PAIRS = ("launch draw arm selected gpui_seq rune_seq gpui_read_commit_us rune_read_commit_us "
         "rune_minus_gpui_us gpui_view_present_us rune_view_present_us present_delta_us")
SUMMARY = "launch pairs read_commit_delta_us positive_pairs present_delta_us"


def decode(word, location):
    if word == 0:
        assert location == 0
        return None
    y, rows = divmod(location,256)
    assert 8 <= y <= 244 and y % 4 == 0 and rows >= 3 and y + 4*(rows-1) <= 244
    assert word >> 33 == 1 and word & 7 == 4
    colors = [(word >> shift) & 7 for shift in range(30,0,-3)]
    assert set(colors) == {2,5}
    assert all(colors[i] + colors[i+5] == 7 for i in range(5))
    step = sum((color == 2) << i for i,color in enumerate(colors[:5]))
    assert 0 <= step <= 11
    return step


def checked(views, first, num, den, nodes, expected=12):
    shell, *draws = views
    assert len(draws) == (28 if nodes == 1397 else expected) and first in ("A","B")
    cycle = "ABBABAAB" if first == "A" else "BAABABBA"
    result = []
    previous = 0
    for index, log in enumerate([shell,*draws],-1):
        assert all(type(n) is int for n in log)
        total, errors, draw, old, count, selected, lo, ca, start, view, read, end, cb, hi = log
        assert errors == 0 and previous <= lo <= start < view <= read < end <= hi
        for a,media,b in [(lo,ca,start),(end,cb,hi)]:
            assert max(a*num-media*den,media*den-b*num) <= num+2*den
        previous = hi
        if index < 0:
            assert (total,draw,old,count,selected) == (1,0,int(first=="A"),0,0)
        else:
            arm = cycle[index%8]
            assert (total,draw,old,count,selected)==(nodes,index,int(arm=="A"),96,1+index%2)
            result.append([index,arm,selected,start*num//den,end*num//den])
    return result


def buffers(events, negative):
    commands = defaultdict(dict)
    meta = defaultdict(list)
    for kind,seq,at,a,b in events:
        assert all(type(v) is int and v >= 0 for v in (seq,at,a,b)) and at
        if not seq:
            assert kind in ("clock","calibrate")
            meta[kind].append((at,a,b))
        else:
            assert kind in ("acquire","request","commit","direct","shown","complete","code")
            assert kind not in commands[seq]
            commands[seq][kind] = (at,a,b)
    (start,num,den), = meta["clock"]
    assert num and den and len(meta["calibrate"]) == len(commands)+1
    for lo,t,hi in meta["calibrate"]:
        assert start <= lo <= hi and max(lo-t,t-hi)*den <= num+2*den
    assert sorted(commands)==list(range(1,len(commands)+1)) and commands
    rows, seen = [], set()
    last = start
    for seq in sorted(commands):
        cmd = commands[seq]
        acquired,ident,fmt = cmd["acquire"]
        assert ident not in seen and fmt == 80
        seen.add(ident)
        if not {"commit","direct","complete","code"} <= set(cmd):
            # The observer may stop while a final drawable is still in flight.
            assert seq == len(commands) and "shown" not in cmd and "code" not in cmd
            rows.append([seq,ident,None,cmd.get("commit",("",))[0],"","","","incomplete","","",""])
            continue
        commit,returned,_ = cmd["commit"]
        direct,did,_ = cmd["direct"]
        complete,status,gpu = cmd["complete"]
        copied,word,location = cmd["code"]
        assert start <= acquired <= commit <= returned and last <= commit <= direct
        assert commit <= complete == copied and status == 4 and did == ident
        last = commit
        if "request" in cmd:
            request,rid,_ = cmd["request"]
            assert rid == ident and acquired <= request <= commit
        stamp = witness = ""
        state = "missing"
        if "shown" in cmd:
            witness,sid,stamp = cmd["shown"]
            assert sid == ident and direct <= witness
            state = "zero"
            if stamp:
                assert not negative and commit <= stamp <= witness
                state = "positive"
        step = decode(word,location)
        rows.append([seq,ident,step,commit,gpu,witness,stamp,state,word,*divmod(location,256)])
    return num,den,rows


def detached(path):
    events = []
    for line in Path(path).read_text().splitlines():
        kind,*values = re.fullmatch(r"hardware ([a-z]+) (\d+) (\d+) (\d+) (\d+)",line).groups()
        events.append([kind,*map(int,values)])
    _,_,rows = buffers(events,True)
    assert [r[2] for r in rows] == list(range(12))*2
    assert [e[1] for e in events if e[0]=="request"] == list(range(13,25))
    return [["detached","control",0,*r] for r in rows]


def link(batch, event):
    assert event["bounded"] and event["exit"] is None and event["pid"]>0
    assert event["lines"] == [len(event["events"]), len(event["views"])]
    assert re.fullmatch(r"(VirtualMac|Mac[A-Za-z]*)\d+,\d+",event["model"])
    num,den,receipts = buffers(event["events"],event["model"].startswith("VirtualMac"))
    # One archived first pilot was cut short by the initial launcher's fixed sleep.
    # Its identified prefix stays separate from every complete pilot and paired run.
    expected = 11 if batch == "first-pilot" and event["host"] == "rune" else 12
    views = checked(event["views"],event["first"],num,den,1408,expected)
    identified = [r for r in receipts if r[2] is not None]
    assert [k for k,_ in groupby(identified,key=lambda r:r[2])] == list(range(expected))
    prefix = [batch,event["host"],event["launch"]]
    samples = []
    for draw,arm,selected,start,end in views:
        copies = [r for r in identified if r[2] == draw]
        seq,identifier,_,commit,gpu,_,shown,status,*_ = copies[0]
        assert end <= commit
        if draw+1 < len(views):
            assert commit < views[draw+1][3]
        positive = [r for r in copies if r[7] == "positive"]
        earliest = min(positive,key=lambda r:r[6]) if positive else None
        samples.append([*prefix,draw,arm,selected,seq,identifier,start,end,commit,gpu,shown,status,
                        (commit-end)/1000,(shown-start)/1000 if shown else "",(commit-start)/1000,
                        len(copies),len(positive),earliest[0] if earliest else "",
                        earliest[6] if earliest else "",(earliest[6]-start)/1000 if earliest else ""])
    return samples,[[*prefix,*row] for row in receipts]


def matched(samples):
    pairs, summary = [], []
    for launch in range(1,5):
        pair = []
        for draw in range(4,12):
            left,right = sorted([r for r in samples if r[2:4]==[launch,draw]],key=lambda r:r[1])
            assert left[1]=="gpui" and right[1]=="rune" and left[4:6] == right[4:6]
            assert left[0] == right[0] == "paired"
            x,y = left[15],right[15]
            pair.append([launch,draw,*left[4:6],left[6],right[6],left[14],right[14],right[14]-left[14],
                         x,y,y-x if x!="" and y!="" else ""])
        positive = [r[-1] for r in pair if r[-1]!=""]
        summary.append([launch,len(pair),median(r[8] for r in pair),len(positive),
                        median(positive) if len(positive)==len(pair) else ""])
        pairs.extend(pair)
    return pairs,summary

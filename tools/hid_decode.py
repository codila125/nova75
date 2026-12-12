import sys
MAIN={0x8:"Input",0x9:"Output",0xB:"Feature",0xA:"Collection",0xC:"End Collection"}
GLOB={0x0:"Usage Page",0x1:"Logical Min",0x2:"Logical Max",0x3:"Physical Min",0x4:"Physical Max",0x5:"Unit Exp",0x6:"Unit",0x7:"Report Size",0x8:"Report ID",0x9:"Report Count",0xA:"Push",0xB:"Pop"}
LOC={0x0:"Usage",0x1:"Usage Min",0x2:"Usage Max"}
COLL={0:"Physical",1:"Application",2:"Logical"}
def decode(b):
    i=0; ind=0; out=[]
    while i<len(b):
        p=b[i]; sz=[0,1,2,4][p&3]; t=(p>>2)&3; tag=p>>4
        data=b[i+1:i+1+sz]; v=int.from_bytes(data,"little") if data else 0
        sv=int.from_bytes(data,"little",signed=True) if data else 0
        if t==0:
            name=MAIN.get(tag,f"Main{tag:x}")
            if name=="End Collection": ind-=1
            extra=COLL.get(v,hex(v)) if name=="Collection" else (f"0x{v:02x} ({'Const' if v&1 else 'Data'},{'Var' if v&2 else 'Array'},{'Rel' if v&4 else 'Abs'})" if name in("Input","Output","Feature") else "")
        elif t==1: name=GLOB.get(tag,f"G{tag:x}"); extra=hex(v) if name=="Usage Page" else str(sv if "Min" in name or "Max" in name else v)
        else: name=LOC.get(tag,f"L{tag:x}"); extra=hex(v)
        out.append(f"{b[i:i+1+sz].hex(' '):<15} {'  '*ind}{name} {extra}")
        if name=="Collection": ind+=1
        i+=1+sz
    return "\n".join(out)
for f in sys.argv[1:]:
    b=open(f,"rb").read(); print(f"## {f} ({len(b)} bytes)\n"+b.hex(" ")+"\n"+decode(b)+"\n")

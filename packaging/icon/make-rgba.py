# Erzeugt aus funkloch-256.png die rohe RGBA-Datei für das Fenster-Symbol (nur Python-Standardbibliothek):
#   sips -z 64 64 packaging/icon/funkloch-256.png --out /tmp/funkloch-64.png   (oder ein anderes Werkzeug zum Verkleinern)
#   python3 -I packaging/icon/make-rgba.py /tmp/funkloch-64.png packaging/icon/funkloch-64.rgba
import sys, zlib, struct
d = open(sys.argv[1],'rb').read()
p = 8; idat = b''
while p < len(d):
    n, t = struct.unpack('>I4s', d[p:p+8]); c = d[p+8:p+8+n]; p += 12+n
    if t == b'IHDR': w,h,bd,ct = struct.unpack('>IIBB', c[:10]); assert bd==8 and ct in (2,6) and c[12]==0
    if t == b'IDAT': idat += c
raw = zlib.decompress(idat); bpp = 4 if ct==6 else 3; st = w*bpp
out = bytearray(); prev = bytearray(st); i = 0
for y in range(h):
    f = raw[i]; line = bytearray(raw[i+1:i+1+st]); i += 1+st
    for x in range(st):
        a = line[x-bpp] if x>=bpp else 0; b = prev[x]; c2 = prev[x-bpp] if x>=bpp else 0
        if f==1: line[x]=(line[x]+a)&255
        elif f==2: line[x]=(line[x]+b)&255
        elif f==3: line[x]=(line[x]+(a+b)//2)&255
        elif f==4:
            pa=abs(b-c2); pb=abs(a-c2); pc=abs(a+b-2*c2)
            pr = a if pa<=pb and pa<=pc else (b if pb<=pc else c2)
            line[x]=(line[x]+pr)&255
    prev = line
    for x in range(w):
        px = line[x*bpp:x*bpp+bpp]; out += px if bpp==4 else px+b'\xff'
open(sys.argv[2],'wb').write(out); print(w,h,len(out))

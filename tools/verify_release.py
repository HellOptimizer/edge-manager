# -*- coding: utf-8 -*-
"""Preuve de correspondance : EdgeManager-3.0.0.exe publié <-> exe recompilé depuis les sources (25/11/2026).
Le compilateur C# de Windows (.NET Framework 4.8) n'est pas déterministe : chaque compilation reçoit
  * un horodatage PE (4 octets de l'en-tête) ;
  * un identifiant unique de module (MVID, GUID de 16 octets) ;
  * le même GUID écrit en texte dans le nom de la classe <PrivateImplementationDetails>{...}.
Le script neutralise exactement ces trois champs dans les deux fichiers, puis exige l'égalité de tout le reste.
Usage : python -I -X utf8 verify_edgemanager.py <exe publié> <exe recompilé>"""
import re, struct, sys, uuid
from pathlib import Path

sys.stdout.reconfigure(encoding='utf-8')


def normalize(data: bytes):
    data = bytearray(data)
    pe = struct.unpack_from('<I', data, 0x3C)[0]
    assert data[pe:pe + 4] == b'PE\0\0'
    stamp = struct.unpack_from('<I', data, pe + 8)[0]
    struct.pack_into('<I', data, pe + 8, 0)
    m = re.search(rb'<PrivateImplementationDetails>\{([0-9A-F-]{36})\}', bytes(data))
    assert m, 'classe <PrivateImplementationDetails>{GUID} introuvable'
    text = m.group(1)
    guid = uuid.UUID(text.decode()).bytes_le
    n_text = bytes(data).count(text); n_bin = bytes(data).count(guid)
    data[:] = bytes(data).replace(text, b'0' * 36).replace(guid, b'\0' * 16)
    return bytes(data), stamp, text.decode(), n_text, n_bin


published, rebuilt = (Path(p).read_bytes() for p in sys.argv[1:3])
print('taille', len(published), 'octets (publié) /', len(rebuilt), 'octets (recompilé)')
diff = sum(a != b for a, b in zip(published, rebuilt)) + abs(len(published) - len(rebuilt))
print('octets différents avant neutralisation :', diff)
(a, sa, ga, ta, ba), (b, sb, gb, tb, bb) = normalize(published), normalize(rebuilt)
print(f'publié    : horodatage {sa:#x}, MVID {ga} (texte ×{ta}, binaire ×{ba})')
print(f'recompilé : horodatage {sb:#x}, MVID {gb} (texte ×{tb}, binaire ×{bb})')
same = a == b
print('après neutralisation de l\'horodatage et du MVID :', 'IDENTIQUES' if same else 'ÉCART TROUVÉ',
      '' if same else f'({sum(x != y for x, y in zip(a, b))} octets)')
sys.exit(0 if same else 1)

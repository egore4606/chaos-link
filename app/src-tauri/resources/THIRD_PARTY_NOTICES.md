# Third-Party Components

Chaos Link bundles one unmodified official third-party executable:

- **cloudflared 2026.5.2** (Windows amd64)
  - License: Apache License 2.0 (see `LICENSE-cloudflared.txt` in this folder)
  - Source: https://github.com/cloudflare/cloudflared/tree/2026.5.2
  - Pinned SHA-256: `20b9638f685333d623798e733effbad2487093f15ba592f6c7752360ff3b7ab7`

The checksum is verified at build time before packaging. No third-party binaries
are downloaded during installation.

The program itself is built with Tauri (MIT or Apache License 2.0), React (MIT)
and other open-source libraries listed in `app/Cargo.lock` and
`app/ui/package-lock.json` of the source repository.

## Pictures and sounds

Drawn for Chaos Link: the ad, the cockroach, and the starter jumpscares `bobr`, `kotik` and `anketa`.
The voice in the ad is spoken by espeak-ng.

Public domain (CC0) from https://opengameart.org: parts of the jumpscare sounds.

**Not freely licensed.** These jumpscares and sounds were taken from the web for a private project among
friends. They belong to their authors, are not covered by the licence of Chaos Link, and must be replaced
before the program is sold, carries ads or is promoted to a wide audience:

- `freddy`, `foxy`: animations from Five Nights at Freddy's, copyright Scott Cawthon, by way of the
  Five Nights at Freddy's Wiki (https://freddy-fazbears-pizza.fandom.com)
- `mokryi-kot`, `goomba`: animations from https://tenor.com; Goomba is a character of Nintendo
- the footsteps: `player/footsteps/new/{concrete_ct,metal_grate,wood,gravel}` from Counter-Strike 2 / CS:GO, copyright Valve Corporation (public mirror: https://github.com/sourcesounds/csgo)
- meme and game sounds in these and other jumpscares: https://www.myinstants.com

## Fonts

- **Onest**: Copyright 2021 The Onest Project Authors (https://github.com/simpals/onest)
- **Dela Gothic One**: Copyright 2020 The Dela Gothic Project Authors (https://github.com/syakuzen/DelaGothic)

This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
http://scripts.sil.org/OFL


-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.

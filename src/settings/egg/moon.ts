import type { Picture } from "./picture";

/** By night an astronaut at work on the moon, by day the same one on a day off. */
export const moon: Picture = {
  words: { left: 37, bottom: 30 },
  dark: `



......................*
........................................................................+


..........................................................+
......+



...............................................+

...................................+............................................*



..................................................................................................+



....................................mmmmmm....................mvvvvvvv
...................................mmmmmmmm...................mvvllvvv
...................................mkkkkkkm...................mvvllvvv
...................................mkookkkm...................mvvvvvvv
...................................mkkkkkkm...................m
...................................mmmmmmmm...................m
....................................gmmmmg....................m
...................................mmmvvmmm...................m
..................................mm.mmmm.mm..................m
..................................mm.mmmm.mm..................m
.....................................mmmm.....................m
.....................................mm.mm....................m
.....................................mm.mm....................m
....................................ggg.ggg...................m
..........................................ggggggggggggggggggggm
...................................gggggggsssssssssssssssssssssggggggg
..............................gggggssssssshhhhhhhhhhhhhhhhhhhhhsssssssggggg
..........................ggggssssshhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhsssssgggg
......................ggggsssshhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhssssgggg
...................gggsssshhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhqqqqqqqqhhhhhssssggg
................gggssshhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhqqqqqqhhhhhhhhhhsssggg
.............gggssshhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhsssggg
..........gggssshhhhhhqqqqqqhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhsssggg
........ggssshhhhhhhhhhqqqqhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhsssgg
......ggsshhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhqqqqqhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhssgg
....ggsshhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhqqqhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhqqqqqhhhhhhhhssgg
..ggsshhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhqqqhhhhhhhhhhhssgg
ggsshhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhssg
`,
  light: `






...................................................................................WWWWW
.................................................................................WWWWWWWWWWW
................................................................................WWWWWWWWWWWWWW
..........OOOO
........OOOOOOOO
.......OOOOOOOOOO
.......OOOOOOOOOO
......OOOOOOOOOOOO
......OOOOOOOOOOOO
......OOOOOOOOOOOO
......OOOOOOOOOOOO
.......OOOOOOOOOO
.......OOOOOOOOOO
........OOOOOOOO
..........OOOO

....................................ssssss.............................vv
...................................swwwwwws........................vvwwwwwwvv
...................................skkkkkks.....................vvvvwwwwwwwwvvvv
...................................skookkks....................vvvvwwwwwwwwwwvvvvv
.................................l.skkkkkks...................vvvvvwwwwwwwwwwvvvvvv
.................................ll.swwwwws..................vvvvvwwwwwwwwwwwwvvvvvv
..................................ll.sssssssss...............s.VV..ss..sg..ss..VV..s.......g
...................................llswwvvwwwws........................sg.................sss
....................................llswwwwwwwwsssssss.ss..............sg................swwws
.....................................llsswwwwwwwwwwwwwsws..............sg................swkws
.......................xxxxxxxxxxxxxxxlllssssswwwwwwwwwws..............sg...............sssssss
..................xxxxxzzzzzzzzzzzzzzzzlllllllssssssssssxxxxxxxxx......sg...............ooooooo
...............xxxzzzzzzzzzzzzzzzzzzzzdzzlllllllllllllzzzzzzzzszzxxxxxxsgxxxxxxxx........s.s.s
..............xzzzzzzzzzzzzzzzzzzzzzzdzdzzzzzzzzzdzzdzzzzzzzzszzzzzzzzzsgzzzzzzzzxxxxx..s..s..s
............xxzzzzzzzzzzzzzzzzzzzzzzdzzzdzzzzzzzdzzzzdzzzzzzooozzzzzzzzsgzzzzzzzzzzzzzxxxx
...........xzzzzzzzzzzzzzzzzzzzzzzzuuuuuuuuuuuuuuuuuuuuuuuzzooozzzzzzzzsgzzzzzzzzzzzzzzzzzxx
.........xxzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzooouuuuuuuusguuuuuuuuuuuuuzzzzzzx
........xzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzuuuuuuuuuuuuuuuuuuuuzzzzzzzzzzxx
.......xzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzx
......xzzzzZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZxxxxxxZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZzzzzx
.....xzzzZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZzzzzx
....xzzzZZZZZZxxxxxxxxxZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZzzzx
....zzzZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZxxxxxxxxxxZZZZZZZZZZZZZZZZZZZZzzzx
...xzzZZZZZZZZZZZZZZZZZZZZZZZZxxxxxxxxxxxxZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZzzz
..xzzZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZxxxxxxxxxZZZZZZZZZzzx
..zzZZZZZZZZZZZZZZxxxxxxZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZzzx
..zzZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZzz
..zZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZzz
`,
};

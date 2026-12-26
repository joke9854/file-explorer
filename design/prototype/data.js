// Made-up files and folders. Sizes are in bytes, dates are local.
const KB=1024,MB=KB*KB,GB=MB*KB;
const TAGS={work:{n:'Work',c:'#4f9fd8'},trip:{n:'Trips',c:'#e2a33a'},keep:{n:'Keep',c:'#5fb878'},send:{n:'To send',c:'#c77bd0'}};
let uid=0;
const D=(n,kids=[],o={})=>({id:++uid,n,dir:1,kids,when:o.when||'2026-12-20T18:04',...o});
const F=(n,size,when,o={})=>({id:++uid,n,size,when,...o});
const PC=D('This PC',[
 D('Desktop',[F('Lista della spesa.txt',412,'2026-12-22T19:10',{text:'latte\npane\ncaffè\npile AA\ncarta da regalo\n'}),D('Da sistemare',[F('Schermata senza titolo.png',310*KB,'2026-12-18T09:12',{art:'web',dim:'1920 × 1080'})]),F('Bolletta luce novembre-dicembre 2026.pdf',228*KB,'2026-12-19T10:40',{art:'pdf',dim:'3 pages'})]),
 D('Downloads',[F('file-explorer-0.6.0.zip',1.9*MB,'2026-12-23T18:22',{pack:[F('file-explorer.exe',4.6*MB,'2026-12-23T18:20'),F('README.txt',2*KB,'2026-12-23T18:20',{text:'File explorer 0.6.0\n'})]}),F('Modulo iscrizione palestra (compilabile).pdf',640*KB,'2026-12-21T12:05',{art:'pdf',dim:'4 pages'}),F('locandina_concerto_teatro_18-gennaio-2027_alta_risoluzione.png',5.4*MB,'2026-12-20T21:33',{art:'poster',dim:'2480 × 3508'}),D('Font',[F('OFL.txt',4*KB,'2026-12-02T10:00',{text:'SIL Open Font License 1.1\n'})])]),
 D('Documents',[D('Casa',[F('Contratto affitto, firmato.pdf',2.1*MB,'2026-05-02T09:00',{art:'pdf',dim:'12 pages'})]),D('Lavoro',[],{tag:['work'],when:'2026-12-22T17:45'}),F('Curriculum aggiornato a dicembre.pdf',310*KB,'2026-12-11T15:20',{art:'pdf',dim:'2 pages',tag:['work']}),F('Budget 2027, prima bozza.xlsx',52*KB,'2026-12-22T17:44',{tag:['work']})]),
 D('Pictures',[
  D('Vacanze 2026',[
   D('Biglietti e prenotazioni',[F('Carta d’imbarco.pdf',38.2*MB,'2026-08-10T10:00',{art:'pdf',dim:'2 pages'})],{tag:['trip']}),
   D('Raw da sviluppare',[F('DSC_0412.nef',6563*MB,'2026-08-21T22:47')],{when:'2026-12-21T22:47'}),
   D('Video montati per i nonni',[F('Estate, versione breve.mp4',2130*MB,'2026-12-22T21:15',{art:'lake',dur:'6:40'})],{tag:['send'],when:'2026-12-22T21:15'}),
   F('2026-08-14_19-32-05_Tre Cime di Lavaredo al tramonto_HDR.jpg',8.42*MB,'2026-08-14T19:32',{art:'peaks',dim:'4000 × 3000',tag:['keep','trip']}),
   F('Lago di Braies, la mattina presto prima della folla.jpg',7.96*MB,'2026-08-15T06:51',{art:'lake',dim:'4000 × 3000',tag:['trip']}),
   F('Procida_Corricella_dal_traghetto_(2)_ritagliata.jpg',5.13*MB,'2026-08-22T11:08',{art:'houses',dim:'3624 × 2718'}),
   F('Napoli di notte dal balcone.jpg',3.77*MB,'2026-08-23T23:40',{art:'night',dim:'4000 × 3000'}),
   F('Itinerario definitivo con tappe e distributori.png',1.24*MB,'2026-08-10T14:22',{art:'map',dim:'1920 × 1080'}),
   F('Spese divise per persona, versione corretta.xlsx',48.6*KB,'2026-09-02T20:31'),
   F('Traghetto Napoli–Procida, andata e ritorno, 2 adulti.pdf',312*KB,'2026-08-19T09:12',{art:'pdf',dim:'2 pages'}),
   F('Registrazione schermo 2026-12-21 213411 (60 fps).mp4',142*MB,'2026-12-21T21:36',{art:'code',dim:'1920 × 1020',dur:'2:04'}),
   F('Intervista alla nonna, parte 1.mp4',618*MB,'2026-08-29T17:20',{art:'frame',dim:'3840 × 2160',dur:'11:52',tag:['keep']}),
   F('Locandina festa di Ferragosto.png',2.9*MB,'2026-08-09T16:45',{art:'poster',dim:'2480 × 3508'}),
   F('Pagina dell’albergo, orari colazione.png',884*KB,'2026-08-11T10:03',{art:'web',dim:'1920 × 1080'}),
   F('desktop.ini',282,'2026-08-16T10:00',{hidden:1}),
  F('note di viaggio.txt',6.2*KB,'2026-08-25T22:18',{text:'Sabato 15 agosto\nPartenza da Dobbiaco alle 6:10, parcheggio già mezzo pieno.\nGiro del lago in senso antiorario: due ore con le soste.\n\nDomenica 16 agosto\nRifugio chiuso per vento. Tornati giù dal sentiero 101.\n\nDa ricordare\n- il traghetto delle 9:05 è quello lento\n- chiedere le foto a Marta\n'}),
  ],{when:'2026-12-22T21:15'}),
  D('Estate 2025',[F('Tramonto dal faro, versione a colori caldi.jpg',6.02*MB,'2025-08-30T20:14',{art:'peaks',dim:'4000 × 3000'}),F('Barche in porto.jpg',4.4*MB,'2025-08-28T09:30',{art:'houses',dim:'4000 × 3000'})],{when:'2026-11-02T18:30'}),
  D('Screenshots',[['Screenshot 2026-12-18 091204.png','web'],['Screenshot 2026-12-18 091533.png','code'],['Screenshot 2026-12-19 224718.png','map'],['Screenshot 2026-12-20 180102.png','code'],['Screenshot 2026-12-21 213355.png','web'],['Screenshot 2026-12-22 204511.png','night'],['Screenshot 2026-12-22 204530.png','night']].map(([n,a],i)=>F(n,(320+i*171)*KB,`2026-12-${18+(i>>1)}T${10+i}:12`,{art:a,dim:'1920 × 1080'})),{when:'2026-12-22T20:45'}),
  F('Sfondo desktop, montagne.jpg',4.1*MB,'2026-10-04T12:00',{art:'peaks',dim:'3840 × 2160',tag:['keep']}),
 ]),
 D('Music',[D('Vinili digitalizzati',[F('Lato A.flac',312*MB,'2026-03-01T17:00')]),F('Promemoria vocale 3.m4a',2.2*MB,'2026-11-30T08:15')]),
 D('Videos',[D('Serie da vedere',['La casa sul molo - S01E01 - Il giorno in cui arrivò la nebbia (1080p, audio italiano e inglese).mkv','La casa sul molo - S01E02 - Quello che il guardiano non disse a nessuno (1080p, audio italiano e inglese).mkv','La casa sul molo - S01E03 - Tre barche, una sola lanterna (1080p, audio italiano e inglese).mkv','La casa sul molo - S01E04 - Bassa marea (1080p, audio italiano e inglese).mkv'].map((n,i)=>F(n,(1310+i*88)*MB,`2026-11-0${i+3}T21:00`,{art:['lake','frame','night','houses'][i],dim:'1920 × 1080',dur:['52:10','49:38','51:02','58:47'][i]}))),F('Compleanno, brindisi finale.mp4',402*MB,'2026-10-18T22:10',{art:'frame',dim:'1920 × 1080',dur:'3:31',tag:['send']})]),
 D('Windows (C:)',[D('Programmi',[]),D('Windows',[]),D('System Volume Information',[],{denied:1,hidden:1})],{drive:'C',free:43.1*GB,total:475*GB}),
 D('Backup (E:)',[D('Foto',[
   F('Lago di Braies, la mattina presto prima della folla.jpg',4.31*MB,'2026-08-15T06:51',{art:'lake',dim:'2400 × 1800'}),
   F('Napoli di notte dal balcone.jpg',3.77*MB,'2026-08-23T23:40',{art:'night',dim:'4000 × 3000'}),
   D('Estate 2025',[F('Foto.zip',3.4*GB,'2025-09-10T10:00',{pack:[F('Spiaggia al mattino.jpg',5.2*MB,'2025-08-27T08:10',{art:'lake',dim:'4000 × 3000'}),F('Video della vacanza.mp4',3.4*GB,'2025-08-31T19:00',{art:'peaks',dur:'48:20'})]}),F('Tramonto dal faro, versione a colori caldi.jpg',5.87*MB,'2025-08-30T20:14',{art:'peaks',dim:'4000 × 3000'})],{when:'2025-09-10T10:00'})]),D('Nuova cartella',[])],{drive:'E',free:578*GB,total:931*GB}),
]);
(function link(p){for(const k of p.kids){k.up=p;if(k.dir)link(k)}})(PC);
const find=(...p)=>p.reduce((a,n)=>a.kids.find(k=>k.n==n),PC);

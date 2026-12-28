// Six arbres, trois niveaux de détail, en OBJ. Usage : ARBRES_SOURCES=… node arbres.mjs DOSSIER ; lancé par arbres.sh
// Le tronc de la carte reste l'objet solide, jusqu'à 7 m ; rien d'un houppier ne descend plus bas.
import {register} from 'node:module';import {writeFileSync,mkdirSync} from 'node:fs';import {pathToFileURL} from 'node:url';
register('./arbres-crochets.mjs',import.meta.url);
const {Tree,TreePreset}=await import(new URL('./ez-tree/src/lib/index.js',pathToFileURL(process.env.ARBRES_SOURCES+'/')).href);
const S=process.argv[2],LIBRE=7;mkdirSync(S,{recursive:true});
// Le tremble est élancé : à 0,35 m de rayon il ferait 34 m de haut. Il est plus fin que le tronc de la carte.
const N=[{},{sectionStride:3,segmentFactor:.75,leafStride:2,leafScale:1.4,billboard:'single'},{sectionStride:6,segmentFactor:.4,leafStride:5,leafScale:2.2,billboard:'single'}];
const M=[['Frene1','Ash Medium',36330],['Frene2','Ash Medium',7],['Chene1','Oak Medium',35729],['Chene2','Oak Medium',7],['Tremble','Aspen Medium',18020,.22],['Pin','Pine Medium',13977]];
for(const [nom,modele,graine,RAYON=.35] of M){
 if(!TreePreset[modele])throw Error('modèle inconnu : '+modele);const t=new Tree();t.loadPreset(modele);t.options.seed=graine;t.generate();
 const e=RAYON/t.options.branch.radius[0];let monte=0;
 N.forEach((d,k)=>{
  const g=t.createGeometry(d),B=g.branches.attributes,F=g.leaves.attributes;
  // Le tronc est la première branche : ses points sont les premiers. Tout le reste passe au-dessus de 7 m.
  if(!k){let bas=1/0;const s=t.skeleton.branches,tronc=s[0].sections,haut=(p)=>tronc.some(q=>Math.hypot(p[0]-q.origin.x,p[2]-q.origin.z)<=1.3*s[0].baseRadius);
   for(const a of [B.position,F.position])for(let i=0;i<a.count;i++){const p=[a.getX(i),a.getY(i),a.getZ(i)];if(a===F.position||!haut(p))bas=Math.min(bas,p[1])}
   monte=Math.max(0,LIBRE-bas*e)}
  // Axe et rayon du tronc, suivi jusqu'à sa cime par la branche qui part de son bout ; en tête, le nombre de points de son écorce.
  if(!k){const s=t.skeleton.branches,axe=[...s[0].sections];
   for(let suite;suite=s.find((b,i)=>i&&b.sections[0].origin.distanceTo(axe.at(-1).origin)<1e-6&&b.sections[0]!==axe.at(-1)&&!axe.includes(b.sections[1]));)axe.push(...suite.sections.slice(1));
   writeFileSync(`${S}/${nom}_axe.txt`,s[0].sections.length*(s[0].segmentCount+1)+'\n'+axe.map(q=>[100*e*q.origin.x,-100*e*q.origin.z,100*(q.origin.y*e+monte),100*e*q.radius].map(v=>v.toFixed(4)).join(' ')).join('\n')+'\n')}
  const L=[],f=n=>n.toFixed(4);let base=1,tri=0,cime=0;
  for(const [matiere,geo] of [['Bois',g.branches],['Feuilles',g.leaves]]){const A=geo.attributes;
   // Hauteur en y chez ez-tree ; ici x, y au sol, z en haut, en centimètres.
   for(let i=0;i<A.position.count;i++){const z=A.position.getY(i)*e+monte;cime=Math.max(cime,z);
    L.push(`v ${f(100*e*A.position.getX(i))} ${f(-100*e*A.position.getZ(i))} ${f(100*z)}`,`vt ${f(A.uv.getX(i))} ${f(A.uv.getY(i))}`,`vn ${f(A.normal.getX(i))} ${f(-A.normal.getZ(i))} ${f(A.normal.getY(i))}`)}
   L.push(`usemtl ${matiere}`);const I=geo.index;
   for(let i=0;i<I.count;i+=3){L.push('f '+[0,1,2].map(j=>{const v=base+I.getX(i+j);return `${v}/${v}/${v}`}).join(' '));tri++}
   base+=A.position.count}
  const texte=L.join('\n')+'\n';writeFileSync(`${S}/${nom}_${k}.obj`,texte);
  console.log(`${nom}_${k} triangles ${tri} cime ${cime.toFixed(1)} m monté de ${monte.toFixed(1)} m`)})}

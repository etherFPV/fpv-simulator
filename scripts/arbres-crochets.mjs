// ez-tree est écrit pour un navigateur : ses fichiers sont chargés tels quels dans Node, sans l'installer.
import {existsSync,readFileSync} from 'node:fs';import {fileURLToPath,pathToFileURL} from 'node:url';
const TROIS=new URL('./three/build/three.module.js',pathToFileURL(process.env.ARBRES_SOURCES+'/')).href;
export async function resolve(s,c,n){if(s==='three')return{url:TROIS,shortCircuit:true};
 if(s.startsWith('.')&&c.parentURL){const u=new URL(s,c.parentURL);if(!existsSync(fileURLToPath(u))||!/\.\w+$/.test(u.pathname))for(const e of ['.js','/index.js'])if(existsSync(fileURLToPath(u)+e))return{url:u.href+e,shortCircuit:true};if(s.endsWith('.json'))return{url:u.href,shortCircuit:true}}
 return n(s,c)}
export async function load(u,c,n){if(u.endsWith('.json'))return{format:'module',shortCircuit:true,source:'export default '+readFileSync(fileURLToPath(u),'utf8')};
 if(u.includes('/ez-tree/src/lib/'))return{format:'module',shortCircuit:true,source:readFileSync(fileURLToPath(u),'utf8')};return n(u,c)}

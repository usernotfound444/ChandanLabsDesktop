// The eleven existing, publicly published project images ship with the app.
// Future projects can use an owner-controlled raw GitHub screenshot URL.
const bundled = new Set([
  'filesense','campuspilot','lifeledger','netsense','powerwatch',
  'endlessdescent','infinitetower','cloudvault','chandanlabsdesktop','apppilot','docforge'
]);
export function projectImageSources(repo:string,screenshot?:string):string[] {
  const key=repo.toLowerCase();
  const sources:string[]=[];
  if (bundled.has(key)) sources.push('/project-images/'+key+'.png');
  if (screenshot) {
    try {
      const url=new URL(screenshot);
      const [,owner,name,...path]=url.pathname.split('/');
      if (url.protocol==='https:' && url.hostname==='raw.githubusercontent.com' && !url.port &&
          !url.username && !url.password && !url.search && !url.hash &&
          owner?.toLowerCase()==='usernotfound444' && name?.toLowerCase()===key &&
          path.length>=2 && /\.(png|jpe?g|webp|gif)$/i.test(path[path.length-1]||'')) {
        sources.push(url.href);
      }
    } catch { /* Missing, relative or malformed metadata falls back gracefully. */ }
  }
  return sources;
}
export function projectImageLabel(repo:string,name:string):string {
  return repo.toLowerCase()==='endlessdescent'?name+' original game artwork':name+' interface or gameplay preview';
}

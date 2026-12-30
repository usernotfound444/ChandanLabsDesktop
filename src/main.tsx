import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { Activity, ArrowDownToLine, ArrowLeft, ArrowRight, Box, Check, ChevronRight, CircleHelp, Download, ExternalLink, Folder, Gamepad2, HardDrive, Heart, Home, LayoutGrid, Library, ListFilter, LoaderCircle, Menu, Moon, Play, RefreshCw, Search, Settings2, ShieldCheck, Sparkles, Sun, X } from 'lucide-react';
import { listen } from '@tauri-apps/api/event';
import type { LucideIcon } from 'lucide-react';
import type { Installed, Job, Project, Settings, Snapshot } from './types';
import { bytes, dateLabel, newer, packageAsset } from './utils';
import { projectImageSources, projectImageLabel } from './images';
import './style.css';

type Page = 'Home'|'Discover'|'Applications'|'Games'|'My Library'|'Downloads'|'Updates'|'Favorites'|'Storage Management'|'Settings'|'About Chandan Labs';
const nav: {label:Page; icon:LucideIcon; group?:string}[] = [
  {label:'Home',icon:Home,group:'WORKSPACE'}, {label:'Discover',icon:LayoutGrid},
  {label:'Applications',icon:Box}, {label:'Games',icon:Gamepad2},
  {label:'My Library',icon:Library,group:'YOUR DEVICE'}, {label:'Downloads',icon:Download},
  {label:'Updates',icon:RefreshCw}, {label:'Favorites',icon:Heart},
  {label:'Storage Management',icon:HardDrive,group:'PREFERENCES'}, {label:'Settings',icon:Settings2}, {label:'About Chandan Labs',icon:CircleHelp}
];
const call = <T,>(cmd:string, args:Record<string,unknown> = {}) => invoke<T>(cmd,args);
const errorText = (e:unknown) => typeof e === 'string' ? e : e instanceof Error ? e.message : String(e);
const isPackage = (name:string) => /\.(exe|msi|zip)$/i.test(name);
function Mark({small=false}:{small?:boolean}) {
  return <svg className={small?'mark small':'mark'} viewBox="0 0 48 48" aria-hidden="true">
    <path fill="currentColor" d="M31 8H18L7 19v10l11 11h13l10-10H30l-5 5h-5l-7-7v-8l7-7h5l5 5h11z"/>
    <path fill="#80c760" d="M28 21h13l-7 8H22z"/>
  </svg>;
}
function Art({p,large=false}:{p:Pick<Project,'kind'>;large?:boolean}) {
  const game=p.kind==='game';
  return <div className={'art '+(large?'art-large ':'')+(game?'art-game':'art-app')} aria-hidden="true">
    <div className="art-grid"/><div className="art-ring ring-one"/><div className="art-ring ring-two"/>
    <div className="art-tile">{game?<Gamepad2 strokeWidth={1.4}/>:<Box strokeWidth={1.35}/>}</div>
    {large && <><span className="art-cross cross-a">+</span><span className="art-cross cross-b">+</span><span className="art-code">CL / {game?'GAME':'SOFTWARE'}</span></>}
  </div>;
}
type ImageProject = Pick<Project,'repo'|'name'|'kind'|'screenshot'>;
type PreviewMode = 'card'|'hero'|'gallery'|'thumb';
function PreviewImage({p,mode,sources}:{p:ImageProject;mode:PreviewMode;sources:string[]}) {
  const [index,setIndex]=useState(0);
  const source=sources[index];
  return <div className={'project-preview preview-'+mode+(source?'':' preview-fallback')}>
    {source ? <img src={source} alt={mode==='thumb'?'':projectImageLabel(p.repo,p.name)}
      loading={mode==='hero'?'eager':'lazy'} decoding="async" onError={()=>setIndex(i=>i+1)}/>
      : mode==='thumb' ? (p.kind==='game'?<Gamepad2 size={24}/>:<Box size={24}/>)
      : <Art p={p} large={mode!=='card'}/>}
  </div>;
}
function ProjectPreview({p,mode='card'}:{p:ImageProject;mode?:PreviewMode}) {
  const sources=projectImageSources(p.repo,p.screenshot);
  return <PreviewImage key={p.repo+'|'+sources.join('|')} p={p} mode={mode} sources={sources}/>;
}
function ProjectCard({p,favorite,onOpen,onFavorite}:{p:Project;favorite:boolean;onOpen:()=>void;onFavorite:()=>void}) {
  return <article className="project-card">
    <button className="card-art" onClick={onOpen} aria-label={'View '+p.name}>
      <ProjectPreview p={p}/>
    </button>
    <button className={'heart '+(favorite?'active':'')} onClick={onFavorite} aria-label={(favorite?'Remove from':'Add to')+' favorites'}><Heart size={17} fill={favorite?'currentColor':'none'}/></button>
    <div className="card-body">
      <div className="card-meta"><span>{p.kind==='game'?'GAME':'APPLICATION'}</span><span className="meta-dot"/>{p.version?'v'+p.version:'No release'}</div>
      <button className="card-title" onClick={onOpen}>{p.name}<ChevronRight size={17}/></button>
      <p>{p.desc || 'No project description has been published.'}</p>
      <div className="card-foot"><span className={'status-dot '+(p.visibility==='public'?'':'muted')}/>{p.visibility==='public'?'Public repository':p.visibility==='cached public'?'Cached public repository':'Unverified repository'}{p.pre&&<span className="pill">Prerelease</span>}</div>
    </div>
  </article>;
}
function Modal({title,children,onClose}:{title:string;children:React.ReactNode;onClose:()=>void}) {
  useEffect(()=>{const fn=(e:KeyboardEvent)=>{if(e.key==='Escape')onClose();}; window.addEventListener('keydown',fn); return ()=>window.removeEventListener('keydown',fn);},[onClose]);
  return <div className="overlay" onMouseDown={e=>{if(e.target===e.currentTarget)onClose();}}>
    <section className="modal" role="dialog" aria-modal="true" aria-label={title}>
      <div className="modal-head"><h2>{title}</h2><button className="icon-btn" onClick={onClose} aria-label="Close"><X size={19}/></button></div>{children}
    </section>
  </div>;
}
type Dialog = {kind:'install';job:Job}|{kind:'import'}|{kind:'confirm';title:string;body:string;action:()=>Promise<void>}|null;

function App() {
  const [data,setData]=useState<Snapshot|null>(null), [page,setPage]=useState<Page>('Home');
  const [selected,setSelected]=useState<string|null>(null), [query,setQuery]=useState('');
  const [refreshing,setRefreshing]=useState(false), [notice,setNotice]=useState(''), [fatal,setFatal]=useState('');
  const [dialog,setDialog]=useState<Dialog>(null), [risk,setRisk]=useState(false), [destination,setDestination]=useState('');
  const [importRepo,setImportRepo]=useState(''), [importPath,setImportPath]=useState(''), [importVersion,setImportVersion]=useState('');
  const [draft,setDraft]=useState<Settings|null>(null), [storage,setStorage]=useState<Record<string,number>|null>(null);
  const [busy,setBusy]=useState(false), [navOpen,setNavOpen]=useState(false);
  const reload=useCallback(async()=>{const s=await call<Snapshot>('get_snapshot');setData(s);setDraft(s.settings);},[]);
  const toast=useCallback((s:string)=>setNotice(s),[]);
  const refresh=useCallback(async()=>{setRefreshing(true);try{const s=await call<Snapshot>('refresh_catalog');setData(s);setDraft(s.settings);if(s.catalog.warning)toast(s.catalog.warning);}catch(e){toast(errorText(e));}finally{setRefreshing(false);}},[toast]);
  useEffect(()=>{reload().catch(e=>setFatal(errorText(e)));},[reload]);
  useEffect(()=>{const subscription=listen('catalog-refreshed',()=>{void reload();});return()=>{void subscription.then(unlisten=>unlisten());};},[reload]);
  useEffect(()=>{if(!notice)return;const t=setTimeout(()=>setNotice(''),6500);return()=>clearTimeout(t);},[notice]);
  useEffect(()=>{if(!data?.downloads.some(j=>['queued','downloading','verifying'].includes(j.state)))return;
    const t=setInterval(()=>{call<Snapshot>('get_snapshot').then(s=>setData(s)).catch(()=>{});},2000);return()=>clearInterval(t);
  },[data?.downloads]);
  useEffect(()=>{document.documentElement.dataset.theme=data?.settings.theme||'dark';},[data?.settings.theme]);
  useEffect(()=>{if(page==='Storage Management')call<Record<string,number>>('storage_info').then(setStorage).catch(e=>toast(errorText(e)));},[page,toast]);
  async function act(fn:()=>Promise<unknown>, success?:string) {
    setBusy(true);try{await fn();await reload();if(success)toast(success);}catch(e){toast(errorText(e));}finally{setBusy(false);}
  }
  const navigate=(p:Page)=>{setPage(p);setSelected(null);setQuery('');setNavOpen(false);};
  const favorite=(p:Project)=>{void act(()=>call('set_favorite',{repo:p.repo,value:!data?.favorites.includes(p.repo)}));};
  const pickExe=async()=>{const v=await open({multiple:false,filters:[{name:'Windows executable',extensions:['exe']}]});return typeof v==='string'?v:null;};
  const install=(j:Job)=>{setRisk(false); const root=j.asset.name.toLowerCase().endsWith('.zip') && data ? (data.catalog.projects.find(p=>p.repo===j.repo)?.kind==='game'?data.settings.games:data.settings.apps) : '';
    setDestination(root?root.replace(/[\\/]+$/,'')+'\\'+j.title+' '+j.tag:'');setDialog({kind:'install',job:j});};
  const confirm=(title:string,body:string,action:()=>Promise<void>)=>setDialog({kind:'confirm',title,body,action});
  const projects=data?.catalog.projects||[], installed=data?.installed||[], favorites=data?.favorites||[];
  const updates=installed.filter(i=>projects.some(p=>p.repo.toLowerCase()===i.repo.toLowerCase()&&(p.visibility==='public'||p.visibility==='cached public')&&(!p.pre||data?.settings.showPrerelease)&&newer(p.version,i.version)));
  const current=projects.find(p=>p.repo===selected);
  const findProject=(repo:string,name:string,kind='utility'):ImageProject=>projects.find(p=>p.repo.toLowerCase()===repo.toLowerCase())||{repo,name,kind};
  const offlineCatalog=!!data?.catalog.warning?.startsWith('Refresh unavailable');
  const visible=useMemo(()=>{
    let list=[...projects]; if(page==='Applications')list=list.filter(p=>p.kind!=='game'); if(page==='Games')list=list.filter(p=>p.kind==='game'); if(page==='Favorites')list=list.filter(p=>favorites.includes(p.repo));
    if(query.trim()) {const q=query.toLowerCase();list=list.filter(p=>(p.name+' '+p.desc+' '+p.category).toLowerCase().includes(q));}
    return list;
  },[projects,page,favorites,query]);
  if(fatal)return <div className="fatal"><h1>Unable to open desktop library</h1><p>{fatal}</p></div>;
  if(!data)return <div className="fatal"><LoaderCircle className="spin"/> Opening your library…</div>;
  const cards=(list:Project[])=> <div className="card-grid">{list.map(p=><ProjectCard key={p.repo} p={p} favorite={favorites.includes(p.repo)} onOpen={()=>setSelected(p.repo)} onFavorite={()=>favorite(p)}/>)}</div>;
  const search=(value:string)=>{setQuery(value);setSelected(null);if(page!=='Discover')setPage('Discover');};
  const featured=projects.find(p=>p.repo==='FileSense'&&p.verifiedAt)||projects.find(p=>p.verifiedAt)||projects[0];
  const recent=(key:'publishedAt'|'updatedAt')=>projects.filter(p=>p.verifiedAt&&p[key]).sort((a,b)=>(b[key]||'').localeCompare(a[key]||'')).slice(0,4);
  const doDownload=(p:Project)=>{const a=packageAsset(p.assets);if(a)void act(()=>call('queue_download',{repo:p.repo,assetId:a.id}),'Download queued. View progress in Downloads.');};
  const appActions=(i:Installed)=> <div className="actions wrap">
    {i.exe?<button className="primary" onClick={()=>void act(()=>call('launch_app',{id:i.id}),'Application launched.')}><Play size={16}/> Launch</button>:
      i.source!=='registry'&&<button className="secondary" onClick={()=>void (async()=>{try{const path=await pickExe();if(path)await act(()=>call('set_executable',{id:i.id,path}),'Executable selected.');}catch(e){toast(errorText(e));}})()}>Select executable</button>}
    {i.location&&<button className="secondary" onClick={()=>void act(()=>call('open_location',{id:i.id}))}><Folder size={16}/> Folder</button>}
    {i.exe&&<><button className="secondary" onClick={()=>void act(()=>call('create_shortcut',{id:i.id,startMenu:false}),'Desktop shortcut created.')}>Desktop shortcut</button>
    <button className="secondary" onClick={()=>void act(()=>call('create_shortcut',{id:i.id,startMenu:true}),'Start Menu shortcut created.')}>Start Menu shortcut</button></>}
    {i.source!=='registry'&&<button className="text-btn" onClick={()=>confirm('Remove library record?','This removes the launcher record. Files on disk will remain.',async()=>{await call('forget_app',{id:i.id,confirmed:true});})}>Remove record</button>}
  </div>;
  const installedList=(list:Installed[])=>list.length?<div className="list-stack">{list.map(i=><article className="list-item" key={i.id}>
    <ProjectPreview mode="thumb" p={findProject(i.repo,i.name,i.kind)}/><div className="list-content"><h3>{i.name}</h3><p>{i.version?'v'+i.version:'Version unknown'} · {i.source} · {i.location||'Location unknown'}</p>
      <p>Last launch · {dateLabel(i.lastLaunch)}</p>{appActions(i)}</div></article>)}</div>:<Empty icon={Library} title="Your library is empty" text="Import an existing executable or install a public release from Discover."/>;
  return <div className="shell">
    <aside className={'sidebar '+(navOpen?'sidebar-open':'')}>
      <div className="brand"><div className="brand-icon"><Mark/></div><div><strong>Chandan Labs</strong><span>DESKTOP</span></div></div>
      <nav aria-label="Main navigation">{nav.map(({label,icon:Icon,group})=><React.Fragment key={label}>
        {group&&<div className="nav-group">{group}</div>}
        <button className={'nav-item '+(page===label&&!current?'chosen':'')} onClick={()=>navigate(label)}><Icon size={19} strokeWidth={1.8}/><span>{label}</span>{label==='Updates'&&updates.length>0&&<b className="nav-count">{updates.length}</b>}</button>
      </React.Fragment>)}</nav>
      <div className="sidebar-bottom"><div className="device-icon"><Activity size={19}/></div><div><strong>Local workspace</strong><span>Version 1.0.2</span></div></div>
    </aside>
    <main className="main">
      <header className="topbar">
        <button className="icon-btn mobile-menu" onClick={()=>setNavOpen(!navOpen)} aria-label="Toggle navigation"><Menu size={20}/></button>
        <div className="breadcrumb"><span>Workspace</span><ChevronRight size={15}/><strong>{current?current.name:page}</strong></div>
        <div className="top-actions"><label className="search"><Search size={18}/><input value={query} onChange={e=>search(e.target.value)} placeholder="Search projects" aria-label="Search projects"/></label>
          <button className="icon-btn theme-btn" aria-label="Toggle theme" onClick={()=>void act(()=>call('save_settings',{value:{...data.settings,theme:data.settings.theme==='dark'?'light':'dark'}}))}>{data.settings.theme==='dark'?<Sun size={19}/>:<Moon size={19}/>}</button></div>
      </header>
      <div className="content">
        {offlineCatalog&&<div className="catalog-warning" role="status">Catalog refresh is unavailable. Showing the last successful catalog. Downloads require a fresh public release check.</div>}
        {current ? <>
          <button className="back" onClick={()=>setSelected(null)}><ArrowLeft size={16}/> Back to {page}</button>
          <section className="detail-hero"><ProjectPreview p={current} mode="hero"/><div><div className="eyebrow">{current.category||'Chandan Labs project'}</div><h1>{current.name}</h1><p>{current.desc}</p>
            <div className="actions wrap"><button className="primary" disabled={busy||(current.pre&&!data.settings.showPrerelease)} onClick={()=>{if(current.verifiedAt&&packageAsset(current.assets))doDownload(current);else void act(()=>call('verify_project',{repo:current.repo}),'Release verified. Select Download to continue.');}}><ArrowDownToLine size={17}/> {current.verifiedAt&&packageAsset(current.assets)?'Download':'Check release'}</button>
            <button className="secondary" onClick={()=>favorite(current)}><Heart size={16}/> {favorites.includes(current.repo)?'Favorited':'Favorite'}</button>
            <button className="secondary" onClick={()=>void act(()=>call('open_link',{url:'https://github.com/usernotfound444/'+current.repo}))}><ExternalLink size={16}/> Repository</button>
            {current.releaseUrl&&<button className="secondary" onClick={()=>void act(()=>call('open_link',{url:current.releaseUrl}))}>Release <ExternalLink size={15}/></button>}</div></div></section>
          {current.pre&&!data.settings.showPrerelease&&<p className="catalog-warning">Enable Show prereleases in Settings to download this release.</p>}
          <div className="detail-grid"><section className="panel"><h2>Project details</h2><dl><dt>Latest version</dt><dd>{current.version||'Unavailable'}</dd><dt>Release status</dt><dd>{current.pre?'Prerelease':'Stable or unavailable'}</dd><dt>Download size</dt><dd>{bytes(packageAsset(current.assets)?.size)}</dd><dt>Repository</dt><dd>{current.visibility}</dd><dt>Signature</dt><dd>Checked after download</dd></dl></section>
          <section className="panel"><h2>Features</h2>{current.features.length?<ul>{current.features.map(f=><li key={f}>{f}</li>)}</ul>:<p>No features published.</p>}<h2>Known limitations</h2><p>{current.limits||'No limitations published.'}</p></section></div>
          {projectImageSources(current.repo,current.screenshot).length>0&&<section className="panel"><h2>{current.repo.toLowerCase()==='endlessdescent'?'Game artwork':'Screenshot'}</h2><ProjectPreview p={current} mode="gallery"/></section>}
          <section className="panel"><h2>Release notes</h2><p className="notes">{current.notes||'No release notes available.'}</p></section>
          {current.assets.filter(a=>isPackage(a.name)).length>1&&<section className="panel"><h2>Release packages</h2>{current.assets.filter(a=>isPackage(a.name)).map(a=><div className="asset-row" key={a.id}><span>{a.name} · {bytes(a.size)}</span><button className="secondary" disabled={busy||!current.verifiedAt||(current.pre&&!data.settings.showPrerelease)} onClick={()=>void act(()=>call('queue_download',{repo:current.repo,assetId:a.id}),'Download queued.')}>Download</button></div>)}</section>}
        </> : <>
          {page==='Home'&&featured&&<>
            <div className="page-heading home-heading"><div><div className="eyebrow"><span className="eyebrow-line"/> DESKTOP WORKSPACE</div><h1>Welcome to Chandan Labs</h1><p>Your applications, games, and updates in one place.</p></div>
              <button className="secondary refresh" onClick={()=>void refresh()} disabled={refreshing}><RefreshCw size={16} className={refreshing?'spin':''}/>{refreshing?'Refreshing':'Refresh catalog'}</button></div>
            <section className="spotlight"><div className="spotlight-copy"><div className="spot-label"><Sparkles size={15}/> PROJECT SPOTLIGHT</div>
              <h2>{featured.name}</h2><p>{featured.desc||'Explore this Chandan Labs project.'}</p>
              <div className="actions"><button className="primary" onClick={()=>setSelected(featured.repo)}>Explore project <ArrowRight size={17}/></button>
              <span className="spot-version">{featured.version?'v'+featured.version:'Release unavailable'}{featured.pre?' · Prerelease':''}</span></div></div>
              <ProjectPreview p={featured} mode="hero"/>
            </section>
            <div className="section-heading"><div><div className="eyebrow">CATALOG</div><h2>Explore projects</h2></div><button className="text-btn" onClick={()=>navigate('Discover')}>View all <ArrowRight size={16}/></button></div>
            {cards(projects.slice(0,6))}
            <div className="detail-grid recent-grid">
              {([['Recently released','publishedAt'],['Recently updated','updatedAt']] as const).map(([title,key])=>
                <section className="panel" key={key}><h2>{title}</h2>
                  {recent(key).length?recent(key).map(p=><button className="recent-row" key={p.repo} onClick={()=>setSelected(p.repo)}>
                    <ProjectPreview p={p} mode="thumb"/><span>{p.name}<small>{dateLabel(p[key])}</small></span><ChevronRight size={16}/>
                  </button>):<p>No verified dates available.</p>}
                </section>)}
            </div>
          </>}
          {(['Discover','Applications','Games','Favorites'] as Page[]).includes(page)&&<>
            <div className="page-heading"><div><div className="eyebrow"><span className="eyebrow-line"/> CATALOG</div><h1>{page}</h1><p>{query?'Search results for “'+query+'”':page==='Favorites'?'Projects saved for quick access.':'Browse Chandan Labs software and games.'}</p></div>
            <button className="secondary" onClick={()=>void refresh()} disabled={refreshing}><RefreshCw size={16} className={refreshing?'spin':''}/> Refresh</button></div>
            <div className="results-line"><ListFilter size={16}/> {visible.length} projects</div>
            {visible.length?cards(visible):<Empty icon={Search} title="No projects found" text="Try a different search or browse Discover."/>}
          </>}
          {page==='My Library'&&<><div className="page-heading"><div><div className="eyebrow">YOUR DEVICE</div><h1>My Library</h1><p>Installed applications and games, ready to launch.</p></div>
            <button className="primary" onClick={()=>{setImportRepo(projects[0]?.repo||'');setImportPath('');setImportVersion('');setDialog({kind:'import'});}}>Import application</button></div>{installedList(installed)}</>}
          {page==='Downloads'&&<><div className="page-heading"><div><div className="eyebrow">YOUR DEVICE</div><h1>Downloads</h1><p>Manage transfers and review package integrity.</p></div></div>
            {data.downloads.length?<div className="list-stack">{data.downloads.map(j=><article className="list-item" key={j.id}><ProjectPreview mode="thumb" p={findProject(j.repo,j.title)}/><div className="list-content">
              <h3>{j.title} <span className="pill">{j.tag}</span></h3><p>{j.asset.name} · {j.state} · {bytes(j.bytes)} / {bytes(j.asset.size)}</p>
              {['queued','downloading','verifying'].includes(j.state)&&<><progress max={j.asset.size||1} value={j.bytes}/><p>{bytes(j.speed)}/s {j.speed>0&&' · '+Math.ceil((j.asset.size-j.bytes)/j.speed)+'s remaining'}</p></>}
              {j.state==='complete'&&<p><ShieldCheck size={15}/> {j.integrity} · Signature: {j.signature}</p>}
              {j.error&&<p className="error-text">{j.error}</p>}
              <div className="actions wrap">
                {['queued','downloading'].includes(j.state)&&<button className="secondary" onClick={()=>void act(()=>call('download_action',{id:j.id,action:'pause'}))}>Pause</button>}
                {['queued','downloading','paused','failed'].includes(j.state)&&<button className="secondary" onClick={()=>void act(()=>call('download_action',{id:j.id,action:'cancel'}))}>Cancel</button>}
                {['paused','failed'].includes(j.state)&&<button className="secondary" onClick={()=>void act(()=>call('download_action',{id:j.id,action:'resume'}))}>Resume</button>}
                {j.state==='complete'&&<button className="primary" onClick={()=>install(j)}>Review installation</button>}
                {['complete','failed','cancelled','paused'].includes(j.state)&&<button className="text-btn" onClick={()=>confirm('Delete cached download?','Only this launcher download will be removed. Installed applications remain untouched.',async()=>{await call('delete_download',{id:j.id,confirmed:true});})}>Delete cache</button>}
              </div></div></article>)}</div>:<Empty icon={Download} title="No downloads yet" text="Download a release from Discover to see its progress here."/>}</>}
          {page==='Updates'&&<><div className="page-heading"><div><div className="eyebrow">YOUR DEVICE</div><h1>Updates</h1><p>Review available releases for installed products.</p></div><button className="secondary" onClick={()=>void refresh()} disabled={refreshing}><RefreshCw size={16}/> Check for updates</button></div>
            {updates.length?<div className="list-stack">{updates.map(i=>{const p=projects.find(p=>p.repo.toLowerCase()===i.repo.toLowerCase())!;return <article className="list-item" key={i.id}><ProjectPreview mode="thumb" p={p}/><div className="list-content"><h3>{i.name}</h3><p>{i.version} → {p.version}</p><button className="primary" onClick={()=>setSelected(p.repo)}>Review release</button></div></article>;})}</div>:<Empty icon={Check} title="No available updates" text="Check the catalog for newer public releases."/>}</>}
          {page==='Storage Management'&&<><div className="page-heading"><div><div className="eyebrow">PREFERENCES</div><h1>Storage Management</h1><p>Review launcher storage and safely remove cached installers.</p></div></div>
            <div className="detail-grid">{[['Available on download drive','free'],['Drive capacity','total'],['Cached downloads','downloads'],['Known game size','games'],['Known application size','apps']].map(([label,k])=><section className="panel metric" key={k}><span>{label}</span><strong>{storage?bytes(storage[k]):'Loading…'}</strong></section>)}</div>
            <button className="secondary" onClick={()=>navigate('Downloads')}>Manage download cache <ArrowRight size={16}/></button><p className="subtle">Installed sizes are shown when Windows reports them.</p></>}
          {page==='Settings'&&draft&&<><div className="page-heading"><div><div className="eyebrow">PREFERENCES</div><h1>Settings</h1><p>Configure your local workspace.</p></div></div>
            <section className="panel settings"><h2>Appearance</h2><label>Theme<select value={draft.theme} onChange={e=>setDraft({...draft,theme:e.target.value})}><option value="dark">Dark</option><option value="light">Light</option></select></label>
            <h2>Library locations</h2>{([['Downloads','downloads'],['Applications','apps'],['Games','games']] as const).map(([label,k])=><label key={k}>{label}<input value={draft[k]} onChange={e=>setDraft({...draft,[k]:e.target.value})}/></label>)}
            <label>Per-download bandwidth limit (KiB/s, 0 = unlimited)<input type="number" min="0" max="1000000" value={draft.bandwidthKib} onChange={e=>setDraft({...draft,bandwidthKib:Math.max(0,Number(e.target.value))})}/></label>
            <h2>Startup and releases</h2>{([['Notify about available updates','startupCheck'],['Show prereleases','showPrerelease'],['Start with Windows','startWithWindows']] as const).map(([label,k])=><label className="check-label" key={k}><input type="checkbox" checked={draft[k]} onChange={e=>setDraft({...draft,[k]:e.target.checked})}/>{label}</label>)}
            <button className="primary" onClick={()=>void act(()=>call('save_settings',{value:draft}),'Settings saved.')}>Save settings</button></section></>}
          {page==='About Chandan Labs'&&<><div className="page-heading"><div><div className="eyebrow">ABOUT</div><h1>Chandan Labs Desktop</h1><p>Version 1.0.2</p></div></div><section className="panel about"><div className="brand-icon"><Mark/></div><h2>Chandan Labs</h2><p>Native software and game library by B D Chandan Behera.</p><button className="secondary" onClick={()=>void act(()=>call('open_link',{url:'https://github.com/usernotfound444/ChandanLabs'}))}>Visit catalog repository <ExternalLink size={16}/></button></section></>}
        </>}
        <footer className="content-footer"><span className={'status-dot '+(!data.catalog.checkedAt?'muted':'')}/><span>{data.catalog.checkedAt?'Catalog checked '+dateLabel(data.catalog.checkedAt):'Cached catalog · verification pending'}</span>
          {data.catalog.warning&&<span className="footer-warning" title={data.catalog.warning}> · {data.catalog.warning}</span>}</footer>
      </div>
    </main>
    {notice&&<div className="toast" role="status">{notice}<button className="icon-btn" aria-label="Dismiss" onClick={()=>setNotice('')}><X size={15}/></button></div>}
    {dialog?.kind==='confirm'&&<Modal title={dialog.title} onClose={()=>setDialog(null)}><p>{dialog.body}</p><div className="actions"><button className="danger" disabled={busy} onClick={()=>{const a=dialog.action;setDialog(null);void act(a,'Action completed.');}}>Confirm</button><button className="secondary" onClick={()=>setDialog(null)}>Cancel</button></div></Modal>}
    {dialog?.kind==='install'&&<Modal title="Review installation" onClose={()=>setDialog(null)}>
      <ProjectPreview mode="gallery" p={findProject(dialog.job.repo,dialog.job.title)}/><p><strong>{dialog.job.title} {dialog.job.tag}</strong></p><p>{dialog.job.asset.name} · {bytes(dialog.job.asset.size)}</p>
      <div className="review-box">Integrity · {dialog.job.integrity}<br/>Authenticode · {dialog.job.signature}<br/>SHA-256 · <span className="hash">{dialog.job.sha256}</span></div>
      <p>Checksums establish file integrity. Publisher identity depends on a valid signature.</p>
      {dialog.job.repo.toLowerCase()==='chandanlabsdesktop'&&<p>The launcher will close before the approved update installer starts.</p>}
      {dialog.job.asset.name.toLowerCase().endsWith('.zip')&&<label className="field">New extraction folder<input value={destination} onChange={e=>setDestination(e.target.value)}/></label>}
      {(dialog.job.integrity!=='verified'||(dialog.job.signature!=='Valid'&&!dialog.job.asset.name.toLowerCase().endsWith('.zip')))&&<label className="check-label"><input type="checkbox" checked={risk} onChange={e=>setRisk(e.target.checked)}/> I accept the unsigned or unverified package risk.</label>}
      <div className="actions"><button className="primary" disabled={busy||((dialog.job.integrity!=='verified'||(dialog.job.signature!=='Valid'&&!dialog.job.asset.name.toLowerCase().endsWith('.zip')))&&!risk)} onClick={()=>{
        const j=dialog.job;setDialog(null);void act(()=>j.asset.name.toLowerCase().endsWith('.zip')?call('extract_package',{id:j.id,destination,approved:true,riskAccepted:risk}):call('run_installer',{id:j.id,approved:true,riskAccepted:risk}),'Installation action started.');
      }}>{dialog.job.asset.name.toLowerCase().endsWith('.zip')?'Extract to folder':'Run installer'}</button><button className="secondary" onClick={()=>setDialog(null)}>Cancel</button></div>
    </Modal>}
    {dialog?.kind==='import'&&<Modal title="Import application" onClose={()=>setDialog(null)}>
      <label className="field">Chandan Labs project<select value={importRepo} onChange={e=>setImportRepo(e.target.value)}>{projects.map(p=><option key={p.repo} value={p.repo}>{p.name}</option>)}</select></label>
      <label className="field">Executable path<input value={importPath} onChange={e=>setImportPath(e.target.value)} placeholder="C:\Apps\example.exe"/></label>
      <button className="secondary" onClick={()=>void pickExe().then(p=>{if(p)setImportPath(p);}).catch(e=>toast(errorText(e)))}>Browse executable</button>
      <label className="field">Version (optional)<input value={importVersion} onChange={e=>setImportVersion(e.target.value)}/></label>
      <div className="actions"><button className="primary" disabled={!importRepo||!importPath||busy} onClick={()=>{setDialog(null);void act(()=>call('import_app',{repo:importRepo,path:importPath,version:importVersion,confirmed:true}),'Application imported.');}}>Confirm import</button><button className="secondary" onClick={()=>setDialog(null)}>Cancel</button></div>
    </Modal>}
  </div>;
}
function Empty({icon:Icon,title,text}:{icon:LucideIcon;title:string;text:string}) {
  return <div className="empty"><div className="empty-icon"><Icon size={24}/></div><h2>{title}</h2><p>{text}</p></div>;
}
createRoot(document.getElementById('root')!).render(<React.StrictMode><App/></React.StrictMode>);

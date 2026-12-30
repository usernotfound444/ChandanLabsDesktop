import {describe,expect,it} from 'vitest';
import {projectImageSources,projectImageLabel} from './images';
describe('project preview images',()=>{
  it('bundles an offline preview for every existing project',()=>{
    for (const repo of ['FileSense','CampusPilot','LifeLedger','NetSense','PowerWatch','EndlessDescent','InfiniteTower','CloudVault','ChandanLabsDesktop','AppPilot','DocForge']) {
      expect(projectImageSources(repo)[0]).toBe('/project-images/'+repo.toLowerCase()+'.png');
    }
  });
  it('accepts a future owner-controlled screenshot',()=>{
    const url='https://raw.githubusercontent.com/usernotfound444/NewApp/main/docs/screenshots/overview.png';
    expect(projectImageSources('NewApp',url)).toEqual([url]);
  });
  it('rejects unrelated and malformed image links',()=>{
    for(const url of ['https://example.com/preview.png','https://raw.githubusercontent.com/other/NewApp/main/preview.png','https://raw.githubusercontent.com/usernotfound444/Other/main/preview.png','docs/screenshots/overview.png','https://raw.githubusercontent.com/usernotfound444/NewApp/main/preview.png?q=tracking']) {
      expect(projectImageSources('NewApp',url)).toEqual([]);
    }
    expect(projectImageSources('FileSense','broken')).toEqual(['/project-images/filesense.png']);
  });
  it('labels the original Endless Descent artwork accurately',()=>{
    expect(projectImageLabel('EndlessDescent','Endless Descent')).toContain('artwork');
  });
});

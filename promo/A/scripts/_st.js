const {bundle}=require('@remotion/bundler');const r=require('@remotion/renderer');const path=require('path');
(async()=>{const serveUrl=await bundle({entryPoint:path.resolve('src/index.ts')});
const [out,id,...fs]=process.argv.slice(2);const c=await r.selectComposition({serveUrl,id});
for(const f of fs.map(Number)){await r.renderStill({serveUrl,composition:c,frame:f,output:path.join(out,id+f+'.png'),scale:c.width===1080?0.6:1/3});}})();

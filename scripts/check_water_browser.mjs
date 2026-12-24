#!/usr/bin/env node
// The documented scene command, hardware Chrome, and the actual submitted field/output taps.
import fs from 'node:fs/promises';
import path from 'node:path';
import {spawn, execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {openMotionExport} from './submitted_pixels.mjs';
import zlib from 'node:zlib';
import {surfaceEyeObserver,surfaceTop} from './water_surface_eye.mjs';
import {installWasmReceipt,readWasmReceipt} from './wasm_receipt.mjs';
import {waterOverlayWitness} from './water_overlay_witness.mjs';
import {weatherRoute, applyReplayEdit, capturePassage, measurePassage} from './weather_passage.mjs';
import {mirrorWitness} from './water_mirror_witness.mjs';
import { CHANNEL } from './rust_compiler.mjs';

const mode = process.argv[process.argv.indexOf('--case') + 1];
if (!['first-frame','frames','fixed','realtime','controls','island','bodies','wake','foam','surf','channel','river','river-calm','river-all','fall','rain-puddles','rain-rings','rain-footfall','rain-ground','rain-all','rain-controls','rain-slanted-shelter','rain-moving-boat','under','under-light','clouds','mirror','passage'].includes(mode)) throw Error('use --case first-frame|frames|fixed|realtime|controls|island|bodies|wake|foam|surf|channel|river|river-calm|river-all|fall|rain-puddles|rain-rings|rain-footfall|rain-ground|rain-all|rain-controls|rain-slanted-shelter|rain-moving-boat|under|under-light|clouds|mirror|passage');
const replay = mode === 'passage' && process.env.THRUM_SCENE_REPLAY
  ? JSON.parse(await fs.readFile(path.join(process.env.THRUM_SCENE_REPLAY, 'replay.json'), 'utf8')) : null;
const passage = mode === 'passage' ? weatherRoute(process.env, replay) : null;
const example = 'examples/' + (replay?.example ?? 'water');
const measuring = passage?.mode === 'cadence' || passage?.mode === 'passes';
const fullRain = mode === 'rain-all' || mode === 'rain-controls';
const rainMotion = mode === 'realtime' && ['walk','fill','pan','film-pan','cut'].includes(process.env.THRUM_WATER_RAIN_MOTION)
  ? process.env.THRUM_WATER_RAIN_MOTION : null;
const quarterTurn = mode==='realtime' && process.env.THRUM_WATER_ROUTE==='wind-quarter-turn';
const opticsRoute = ['fixed','realtime'].includes(mode) ? process.env.THRUM_WATER_BROWSER_OPTICS : undefined;
const captureScale = process.env.THRUM_WATER_RENDER_SCALE === undefined ? null : Number(process.env.THRUM_WATER_RENDER_SCALE);
const historyTransitions = mode === 'realtime' && process.env.THRUM_WATER_ROUTE === 'history-transitions';
const liveQuarterTurn = mode==='realtime' && process.env.THRUM_WATER_ROUTE==='live-wind-quarter-turn';
const galeTurn = liveQuarterTurn || quarterTurn;
const surfaceRelative = Boolean(opticsRoute) && process.env.THRUM_WATER_ROUTE === 'surface-relative';
const fixedLivePreset = mode === 'fixed' && surfaceRelative ? process.env.THRUM_WATER_FIXED_LIVE_PRESET : undefined;
const warmFixed = surfaceRelative || (mode === 'fixed' && process.env.THRUM_WATER_ROUTE === 'overlay-witness');
const diveRoute = ['fixed','realtime'].includes(mode) ? process.env.THRUM_WATER_BROWSER_DIVE : undefined;
const surfInspection = process.env.THRUM_WATER_INSPECT_SURF === '1' && ['fixed','realtime'].includes(mode);
const handoffCut = surfInspection && mode === 'realtime' && process.env.THRUM_WATER_ROUTE === 'handoff-cut';
const mirrorRoute = ['fixed','realtime'].includes(mode) ? process.env.THRUM_WATER_BROWSER_MIRROR : undefined;
const mirrorMotion = mode==='realtime'&&Boolean(mirrorRoute);
const mirrorPan = mirrorMotion&&process.env.THRUM_WATER_ROUTE==='mirror-pan';
const mirrorWind = mirrorMotion&&!mirrorPan;
const cloudSelection = process.env.THRUM_WATER_BROWSER_CLOUDS;
const cloudControls = mode === 'clouds' && cloudSelection === 'controls';
const cloudReflection = mode === 'clouds' && cloudSelection === 'reflection';
const cloudMatrix = [
  ...['fair','broken'].flatMap(weather=>[2,40].map(height=>[
    `${weather}-noon-${height}`,`?clouds=${weather}&cloud-height=${height}`,
  ])),
  ...['noon','low'].flatMap(sun=>['offshore','front','inside'].map(view=>[
    `bank-${sun}-${view}`,`?clouds=sea-fog&cloud-sun=${sun}&bank-view=${view}`,
  ])),
  ['lake-dawn','?clouds=dawn-mist'],
  ['lake-dawn-clear','?clouds=dawn-mist&cloud-control=off'],
  ['lake-after','?clouds=dawn-mist&mist-time=after'],
];
const cloudRoute = cloudSelection === 'matrix' ? cloudMatrix[0][1]
  : cloudControls ? '?clouds=dawn-mist&weather-speed=8'
  : cloudReflection ? '?clouds=fair&cloud-height=40' : cloudSelection;
const walk = mode === 'realtime' ? process.env.THRUM_WATER_WALK : undefined;
const dock = mode === 'realtime' ? process.env.THRUM_WATER_DOCK : undefined;
const bankCheck = mode === 'rain-slanted-shelter';
const bank = bankCheck || (mode === 'realtime' && process.env.THRUM_WATER_RAIN === 'slanted-shelter');
const boatCheck = mode === 'rain-moving-boat';
const boat = boatCheck ? process.env.THRUM_WEATHER_PASSAGE ?? 'tower.pair.at1450'
  : mode === 'realtime' ? process.env.THRUM_WEATHER_PASSAGE : undefined;
if (boat && !['tower.pair.at1450','tower.quarter.at1450'].includes(boat))
  throw Error('select the onboard or quartering rain passage');
const shore = Boolean(walk || dock || bank || boat);
const itinerary = process.env.THRUM_WATER_ROUTE ?? '';
const shoreQuery = new URLSearchParams();
if (shore) {
  if ([walk, dock, bank, boat].filter(Boolean).length > 1) throw Error('select one water scene');
  if (walk && !['river','lake','sea','reef'].includes(walk)) throw Error('unknown walk site');
  if (dock && !['boat','barrel'].includes(dock)) throw Error('unknown dock site');
  if (!['','along','cross','outside','ride','play','full','dock','weather'].includes(itinerary)) throw Error('unknown shore route');
  if (itinerary === 'weather') {
    if (!['lake','sea','river'].includes(walk)) throw Error('weather needs a lake, sea or river walk');
    const start = process.env.THRUM_WATER_FRONT_TIME ?? '320';
    const rate = process.env.THRUM_WATER_WEATHER_SPEED ?? '1';
    if (process.env.THRUM_WATER_CLOUDS !== 'front' || !/^\d+$/.test(start) || Number(start) > 65535 ||
        !['1','8','60'].includes(rate) || process.env.THRUM_WATER_CLOUD_CONTROL !== undefined)
      throw Error('weather needs front clouds, an initial age in seconds and a supported rate');
    const air = process.env.THRUM_WATER_FRONT_AIR ?? 'average';
    if (!['average','spatial'].includes(air)) throw Error('front air must be average or spatial');
    shoreQuery.set('front-air',air);
    shoreQuery.set('clouds','front');
    shoreQuery.set('front-time',start);
    shoreQuery.set('weather-speed',rate);
  }
  if (boat) {
    if (itinerary) throw Error('the boat passage selects its own camera');
    shoreQuery.set('passage',boat);
    if (boatCheck) shoreQuery.set('observe','boat');
  } else if (bank) {
    shoreQuery.set('rain','slanted-shelter');
    if (bankCheck) shoreQuery.set('observe','weather');
  } else shoreQuery.set(walk ? 'walk' : 'dock', walk || dock);
  shoreQuery.set('quality', process.env.THRUM_WATER_QUALITY || 'high');
  if (process.env.THRUM_WATER_SAMPLING) shoreQuery.set('sampling',process.env.THRUM_WATER_SAMPLING);
}
const cloudMotion = mode === 'realtime' && Boolean(cloudRoute);
const [width,height] = passage ? passage.extent : bankCheck || boatCheck ? [2560,1440] : mode === 'under-light' || mode === 'mirror' ? [320,180] : ['under','controls'].includes(mode) ? [64,36]
  : cloudMotion || (captureScale === null && mode === 'realtime' && diveRoute && !['under-light','caustic-window'].includes(process.env.THRUM_WATER_ROUTE)
      && process.env.THRUM_WATER_DIVE_TRAVEL===undefined) ? [1280,720]
  : mode === 'clouds' && (!cloudRoute || cloudControls || cloudReflection) ? [640,360]
  : shore || rainMotion || ['fall','rain-rings','rain-footfall','rain-ground','rain-all','rain-controls'].includes(mode) ? [960,540]
  : [2560,1440];
const output = path.resolve(process.env.THRUM_WATER_OUTPUT ?? `tmp/waters-M3/${mode}-${Date.now()}`);
const sceneOutput = path.resolve(process.env.THRUM_SCENE_OUTPUT ?? output);
await fs.mkdir(output,{recursive:true});
const waterHistoryObserver = `
  const writeWaterBuffer=GPUQueue.prototype.writeBuffer;
  globalThis.__waterParameters=null;
  globalThis.__lensHistory=null;
  GPUQueue.prototype.writeBuffer=function(buffer,offset,data,start,size){
    if(buffer.label==='water lens history inputs'&&offset===0){
      const byteStart=(start??0)*(data.BYTES_PER_ELEMENT??1);
      const source=new DataView(data.buffer??data,(data.byteOffset??0)+byteStart,96);
      __lensHistory={lens_admitted:source.getUint32(84,true)!==0,
        lens_previous_admitted:source.getUint32(88,true)!==0,
        lens_medium_compared:source.getUint32(92,true)!==0};
    }
    if(buffer.label==='water parameters'&&offset===0){
      const byteStart=(start??0)*(data.BYTES_PER_ELEMENT??1);
      const source=new DataView(data.buffer??data,(data.byteOffset??0)+byteStart,16);
      __waterParameters={water_history_valid:source.getFloat32(8,true)===0,
        water_previous_seconds:source.getFloat32(4,true)};
    }
    return writeWaterBuffer.apply(this,arguments);
  };
`;
const delay = ms => new Promise(r=>setTimeout(r,ms));
const assert = (ok,text) => {if(!ok) throw Error(text);};
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const lensRoute = (fixture, arm) => `?lens=${fixture}&arm=${arm}`;
const forcingObserver = `
  globalThis.__forcingUploads=[];
  const sendForcingBytes=GPUQueue.prototype.writeBuffer;
  GPUQueue.prototype.writeBuffer=function(buffer,offset,data,start,size){
    if(buffer.label==='sea forcing powers'){
      __forcingUploads.push({offset,bytes:size??data.byteLength});
    }
    return sendForcingBytes.apply(this,arguments);
  };
`;
const lensClock = `
  globalThis.__lensPasses={gather:0,cut:0,composition:0};
  let lensGame;
  Object.defineProperty(window,'game',{
    configurable:true,
    get:()=>lensGame,
    set(game){
      lensGame=game;
      const setVisible=game.set_visible.bind(game);
      game.set_visible=(visible,timestamp)=>{
        globalThis.__lensClockOrigin??=timestamp;
        return setVisible(visible,timestamp);
      };
    },
  });
`;
const lensObserver = lensClock+`
  const watchLensPipeline=(prototype, label, kind)=>{
    const setPipeline=prototype.setPipeline;
    prototype.setPipeline=function(pipeline){
      if(pipeline.label===label)__lensPasses[kind]++;
      return setPipeline.call(this,pipeline);
    };
  };
  watchLensPipeline(GPUComputePassEncoder.prototype,'water gather','gather');
  watchLensPipeline(GPURenderPassEncoder.prototype,'water through lens','composition');
  watchLensPipeline(GPUComputePassEncoder.prototype,'water lens cut','cut');
`;
// Read the published Ground and sky lighting products from ordinary scene submissions.
const cloudObserver = `
  let groundSurface;
  const lighting = {};
  const createTexture=GPUDevice.prototype.createTexture;
  GPUDevice.prototype.createTexture=function(desc){
    if(['sky overlay','atmosphere specular cube'].includes(desc.label)){
      const texture=createTexture.call(this,{...desc,usage:desc.usage|GPUTextureUsage.COPY_SRC});
      lighting[desc.label]=texture;
      return texture;
    }
    if(desc.label!=='cloud surface field')return createTexture.call(this,desc);
    groundSurface=createTexture.call(this,{...desc,usage:desc.usage|GPUTextureUsage.COPY_SRC});
    return groundSurface;
  };
  const groundBuffers={};
  const createBuffer=GPUDevice.prototype.createBuffer;
  GPUDevice.prototype.createBuffer=function(desc){
    if(!['cloud ground frame','cloud fog table'].includes(desc.label))return createBuffer.call(this,desc);
    const buffer=createBuffer.call(this,{...desc,usage:desc.usage|GPUBufferUsage.COPY_SRC});
    groundBuffers[desc.label]=buffer;
    return buffer;
  };
  globalThis.__readGround=async()=>{
    const device=__devices.at(-1);
    const stage=device.createBuffer({size:256,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
    const commands=device.createCommandEncoder();
    // [180,5] is a node of the example's (-320,-225), 2.5 m bed lattice.
    commands.copyTextureToBuffer({texture:groundSurface,origin:[200,92,0]},
      {buffer:stage,bytesPerRow:256},[1,1,1]);
    commands.copyBufferToBuffer(groundBuffers['cloud ground frame'],0,stage,16,16);
    commands.copyBufferToBuffer(groundBuffers['cloud fog table'],32,stage,32,16);
    device.queue.submit([commands.finish()]);
    await stage.mapAsync(GPUMapMode.READ);
    const values=Array.from(new Float32Array(stage.getMappedRange(),0,12));
    stage.unmap();stage.destroy();
    return {surface:values.slice(0,3),lattice:values.slice(4,7),amount:values[9]};
  };
  globalThis.__readGroundLighting=async()=>{
    const device=__devices.at(-1);
    const hashes={};
    for(const name of ['sky overlay','atmosphere specular cube']){
      const texture=lighting[name];
      const {width,height,depthOrArrayLayers}=texture;
      const pitch=Math.ceil(width*8/256)*256;
      const stage=device.createBuffer({size:pitch*height*depthOrArrayLayers,
        usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
      const commands=device.createCommandEncoder();
      commands.copyTextureToBuffer({texture},{buffer:stage,bytesPerRow:pitch,rowsPerImage:height},
        [width,height,depthOrArrayLayers]);
      device.queue.submit([commands.finish()]);
      await stage.mapAsync(GPUMapMode.READ);
      const bytes=new Uint8Array(width*8*height*depthOrArrayLayers);
      const mapped=new Uint8Array(stage.getMappedRange());
      for(let row=0;row<height*depthOrArrayLayers;row++){
        bytes.set(mapped.subarray(row*pitch,row*pitch+width*8),row*width*8);
      }
      stage.unmap();stage.destroy();
      const digest=await crypto.subtle.digest('SHA-256',bytes);
      hashes[name]=Array.from(new Uint8Array(digest),byte=>byte.toString(16).padStart(2,'0')).join('');
    }
    return hashes;
  };
`;
// Change only reflection mip zero immediately before the real water pass.
const reflectionObserver = `
  let reflection, paint;
  globalThis.__reflectionWrites=0;
  const createTexture=GPUDevice.prototype.createTexture;
  GPUDevice.prototype.createTexture=function(desc){
    const texture=createTexture.call(this,desc);
    if(desc.label==='atmosphere specular cube') reflection=texture;
    return texture;
  };
  globalThis.__setReflectionPaint=swap=>{
    const device=__devices.at(-1);
    const shader=device.createShaderModule({code:\`
      @group(0) @binding(0) var output: texture_storage_2d_array<rgba16float,write>;
      @compute @workgroup_size(8,8)
      fn paint(@builtin(global_invocation_id) id:vec3<u32>) {
        let size=textureDimensions(output);
        if any(id.xy>=size) { return; }
        let q=2.0*(vec2<f32>(id.xy)+0.5)/vec2<f32>(size)-1.0;
        let z=array<f32,6>(-q.x,q.x,q.y,-q.y,1.0,-1.0)[id.z];
        let red=vec4(500.0,8.0,4.0,0.0);
        let blue=vec4(4.0,8.0,500.0,0.0);
        textureStore(output,vec2<i32>(id.xy),i32(id.z),select(blue,red,z*\${swap?-1:1}.0>0.0));
      }\`});
    const pipeline=device.createComputePipeline({layout:'auto',compute:{module:shader,entryPoint:'paint'}});
    const view=reflection.createView({dimension:'2d-array',baseMipLevel:0,mipLevelCount:1});
    const group=device.createBindGroup({layout:pipeline.getBindGroupLayout(0),entries:[{binding:0,resource:view}]});
    paint={pipeline,group};
  };
  const beginRender=GPUCommandEncoder.prototype.beginRenderPass;
  GPUCommandEncoder.prototype.beginRenderPass=function(desc){
    if(paint&&desc.label?.endsWith('water surface')){
      const pass=this.beginComputePass({label:'reflection-only water inspection'});
      pass.setPipeline(paint.pipeline);pass.setBindGroup(0,paint.group);
      pass.dispatchWorkgroups(Math.ceil(reflection.width/8),Math.ceil(reflection.height/8),6);pass.end();
      paint=undefined;
      __reflectionWrites++;
    }
    return beginRender.call(this,desc);
  };
`;

function waterChroma(bytes, start, end){
  let sum=0,count=0;
  for(let y=Math.floor(0.68*height);y<0.88*height;y++){
    for(let x=Math.floor(start*width);x<end*width;x++){
      const at=4*(y*width+x);
      sum+=bytes[at]-bytes[at+2];count++;
    }
  }
  return sum/count;
}

const underLightObserver = `
  const mappingBuffers=new WeakSet();
  const gatherBuffers=new WeakSet();
  let submittedShaftExtent;
  const createBuffer=GPUDevice.prototype.createBuffer;
  GPUDevice.prototype.createBuffer=function(desc){
    const buffer=createBuffer.call(this,desc);
    if(desc.label==='Sun-path window mapping') mappingBuffers.add(buffer);
    if(desc.label==='water gather regions') gatherBuffers.add(buffer);
    return buffer;
  };
  const writeBuffer=GPUQueue.prototype.writeBuffer;
  GPUQueue.prototype.writeBuffer=function(buffer,offset,data,...rest){
    // Move only the light window, keeping both the receiver and the caster fixed.
    const shift=Number(new URLSearchParams(location.search).get('shadow-window-shift'));
    if(offset===0&&(gatherBuffers.has(buffer)||(shift&&mappingBuffers.has(buffer)))){
      const bytes=new Uint8Array(data.buffer??data,data.byteOffset??0,data.byteLength);
      const elementBytes=data.BYTES_PER_ELEMENT??1;
      const start=(rest[0]??0)*elementBytes;
      const end=rest[1]===undefined?bytes.length:start+rest[1]*elementBytes;
      if(gatherBuffers.has(buffer)){
        // OpticsInputs.shaft_extent follows five 16-byte vectors in the uniform.
        const extentOffset=5*16;
        const inputs=new DataView(bytes.buffer,bytes.byteOffset+start,end-start);
        submittedShaftExtent=[inputs.getUint32(extentOffset,true),inputs.getUint32(extentOffset+4,true)];
        return writeBuffer.call(this,buffer,offset,data,...rest);
      }
      const copy=bytes.slice(start,end);
      if(copy.length<16)throw Error('incomplete Sun-path window upload');
      const window=new DataView(copy.buffer);
      window.setFloat32(4,window.getFloat32(4,true)+shift,true);
      return writeBuffer.call(this,buffer,offset,copy);
    }
    return writeBuffer.call(this,buffer,offset,data,...rest);
  };
  const lightTextures=new Map();
  const createTexture=GPUDevice.prototype.createTexture;
  GPUDevice.prototype.createTexture=function(desc){
    const texture=createTexture.call(this,desc);
    if(['Sun-path irradiance field','underwater Sun shafts'].includes(desc.label)){
      lightTextures.set(desc.label,texture);
    }
    return texture;
  };
  function half(bits){
    const sign=bits&32768?-1:1, exponent=(bits>>10)&31, significand=bits&1023;
    return exponent===0?sign*significand*2**-24:sign*(1+significand/1024)*2**(exponent-15);
  }
  globalThis.__readUnderLight=async(label,width,height,layers)=>{
    const texture=lightTextures.get(label);
    if(!texture)throw Error('missing submitted '+label);
    const isShafts=label==='underwater Sun shafts';
    let divisor;
    if(isShafts){
      const capacity=[texture.width,texture.height];
      divisor=[2,3,4].find(value=>[width,height].every((view,axis)=>
        Math.min(Math.ceil(view/value),capacity[axis])===submittedShaftExtent?.[axis]));
      if(divisor===undefined)throw Error('invalid submitted shaft extent '+submittedShaftExtent);
      [width,height]=submittedShaftExtent;
    }
    const device=__devices.at(-1), encoder=device.createCommandEncoder();
    const stride=Math.ceil(width*8/256)*256;
    const buffer=device.createBuffer({size:stride*height*layers,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
    encoder.copyTextureToBuffer({texture},{buffer,bytesPerRow:stride,rowsPerImage:height},{width,height,depthOrArrayLayers:layers});
    device.queue.submit([encoder.finish()]);
    await buffer.mapAsync(GPUMapMode.READ);
    const words=new Uint16Array(buffer.getMappedRange());
    let dry=0, wet=0, dryWithRadiance=0;
    if(isShafts){
      for(let y=0;y<height;y++)for(let x=0;x<width;x++){
        const offset=y*stride/2+x*4;
        if(half(words[offset+3])===-1){
          dry++;
          dryWithRadiance+=Number([0,1,2].some(channel=>half(words[offset+channel])!==0));
        }else{
          wet++;
        }
      }
    }
    const values=Array.from({length:layers},(_,layer)=>{
      const field=new Float32Array(width*height);
      for(let y=0;y<height;y++)for(let x=0;x<width;x++){
        field[y*width+x]=half(words[(layer*height+y)*stride/2+x*4]);
      }
      return field;
    });
    buffer.unmap();buffer.destroy();
    if(isShafts){
      const field=values[0];
      const centrePixel=[Math.floor(width/2),Math.floor(height/2)];
      return {negative:field.filter(x=>x<0).length,positive:field.filter(x=>x>0).length,
        peak:field.reduce((a,b)=>Math.max(a,Math.abs(b)),0), center:field[centrePixel[1]*width+centrePixel[0]],
        extent:[width,height],divisor,centrePixel,
        dry,wet,dryWithRadiance};
    }
    const difference=(a,b)=>a.reduce((n,x,i)=>n+Math.abs(x-b[i]),0)/a.length;
    let temporal=null;
    if(globalThis.__lastCaustics)temporal=values.map((field,i)=>difference(field,__lastCaustics[i]));
    globalThis.__lastCaustics=values;
    return {rungs:values.map(field=>({mean:field.reduce((n,x)=>n+x,0)/field.length,
      deviation:field.reduce((n,x)=>n+Math.abs(x-1),0)/field.length})),
      depthDifference:difference(values[2],values[10]),temporal};
  };
`;
const fallObserver = `
  const fallViews=new WeakMap();
  const makeTexture=GPUDevice.prototype.createTexture;
  GPUDevice.prototype.createTexture=function(desc){
    if(desc.format==='rg16float'||desc.format==='r8unorm'||desc.format==='depth32float'){
      desc={...desc,usage:desc.usage|GPUTextureUsage.COPY_SRC};
    }
    return makeTexture.call(this,desc);
  };
  const makeView=GPUTexture.prototype.createView;
  GPUTexture.prototype.createView=function(...args){
    const view=makeView.apply(this,args);
    fallViews.set(view,this);
    return view;
  };
  const render=GPUCommandEncoder.prototype.beginRenderPass;
  globalThis.__fallDraws=0;
  let fallSamples, background, sheetDepth, watchFall=false;
  globalThis.__watchFall=()=>{fallSamples=undefined;watchFall=true;};
  GPUCommandEncoder.prototype.beginRenderPass=function(desc){
    const solid=desc.label?.endsWith('waterfall sheet');
    const colour=desc.label?.endsWith('waterfall translucency');
    if(!solid&&!colour)return render.call(this,desc);
    if(solid)__fallDraws++;
    if(!watchFall)return render.call(this,desc);
    const device=__devices.at(-1);
    const copy=(view,bytes,aspect)=>{
      const source=fallViews.get(view);
      const stride=Math.ceil(source.width*bytes/256)*256;
      const buffer=device.createBuffer({size:stride*source.height,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
      this.copyTextureToBuffer({texture:source,aspect},
        {buffer,bytesPerRow:stride},[source.width,source.height]);
      return {buffer,stride};
    };
    // Read depth before either fall pass, then read the rendered motion
    // and coverage after the colour pass that writes those attachments.
    if(solid){
      const depth=desc.depthStencilAttachment.view;
      background=copy(depth,4,'depth-only');
      const pass=render.call(this,desc);
      const end=pass.end.bind(pass);
      pass.end=()=>{end();sheetDepth=copy(depth,4,'depth-only');};
      return pass;
    }
    if(!background||!sheetDepth)throw Error('waterfall colour drawn without the depth pass');
    watchFall=false;
    const pass=render.call(this,desc);
    const end=pass.end.bind(pass);
    pass.end=()=>{
      end();
      fallSamples=[
        copy(desc.colorAttachments[1].view,4,'all'),
        copy(desc.colorAttachments[2].view,1,'all'),
        sheetDepth,
        background
      ];
      background=undefined;
      sheetDepth=undefined;
    };
    return pass;
  };
  globalThis.__fallInputs=async(width,height)=>{
    if(!fallSamples)throw Error('waterfall frame attachments were not seen');
    const [m,r,d,b]=await Promise.all(fallSamples.map(async({buffer,stride})=>{
      await buffer.mapAsync(GPUMapMode.READ);
      const view=new DataView(buffer.getMappedRange().slice(0));
      buffer.unmap();buffer.destroy();
      return {view,stride};
    }));
    const half=h=>{
      const bits=(h>>>10)&31, fraction=(h&1023)/1024;
      return (h&32768?-1:1)*(bits===0?fraction*2**-14:(1+fraction)*2**(bits-15));
    };
    const rows=[];
    for(let y=0;y<height;y++){
      let count=0,sum=0,minDepth=1,maxDepth=0;
      for(let x=Math.floor(width*.18);x<Math.floor(width*.82);x++){
        const coverage=r.view.getUint8(y*r.stride+x);
        const movement=-half(m.view.getUint16(y*m.stride+4*x+2,true));
        if(coverage<45||movement<=.03||movement>40)continue;
        const depth=d.view.getFloat32(y*d.stride+4*x,true);
        // Contact spray writes its own motion but leaves the opaque depth.
        // The two speed stations use moving fragments on the sheet itself.
        if(depth<=b.view.getFloat32(y*b.stride+4*x,true))continue;
        minDepth=Math.min(depth,minDepth);maxDepth=Math.max(depth,maxDepth);
        count++;sum+=movement;
      }
      if(count>3)rows.push({y,count,motion:sum/count,minDepth,maxDepth});
    }
    return rows;
  };
`;
function riverLook(rgba, station) {
  // Windows stay within the submitted water for the three fixed river lenses.
  const windows={
    riffle:[[0.53,0.64,0.50,0.55]],
    pool:[[0.56,0.64,0.66,0.78]],
    ledge:[[0.24,0.40,0.47,0.60],[0.62,0.75,0.66,0.76]],
  };
  return windows[station].map(([x0,x1,y0,y1])=>{
    let edge=0,bright=0,count=0;
    for(let y=Math.floor(y0*height);y<y1*height;y+=2){
      for(let x=Math.floor(x0*width);x<x1*width;x+=2){
        const at=(y*width+x)*4;
        const [r,g,b]=rgba.subarray(at,at+3);
        const delta=(r+g+b-rgba[at+8]-rgba[at+9]-rgba[at+10])/3;
        edge+=delta*delta;
        if(Math.min(r,g,b)>145&&Math.max(r,g,b)-Math.min(r,g,b)<55)bright++;
        count++;
      }
    }
    return {edge_rms:Math.sqrt(edge/count),bright_cover:bright/count};
  });
}
const frameInfo = text => Object.fromEntries(
  text.split(' ').map(pair => pair.split('=')).map(([key, value]) => [key, Number(value)]),
);
async function until(fn,label,timeout=180000) {
  const end=Date.now()+timeout;
  while(Date.now()<end) {const v=await fn(); if(v)return v; await delay(50);}
  throw Error(`Timed out: ${label}`);
}
class Cdp {
  constructor(socket) {
    this.socket=socket; this.next=0; this.pending=new Map(); this.faults=[];
    socket.onmessage=({data})=>{
      const p=JSON.parse(data), pending=this.pending.get(p.id);
      if(pending) {this.pending.delete(p.id);clearTimeout(pending.timer);p.error?pending.reject(Error(JSON.stringify(p.error))):pending.resolve(p.result);}
      if(p.method==='Runtime.exceptionThrown')this.faults.push(p.params);
      if(p.method==='Runtime.consoleAPICalled'&&p.params.type==='error')this.faults.push(p.params.args.map(a=>a.value??a.description).join(' '));
    };
    socket.onclose=event=>{for(const p of this.pending.values()){clearTimeout(p.timer);p.reject(Error(`CDP closed ${event.code}: ${event.reason}`));}this.pending.clear();};
  }
  call(method,params={},sessionId) {
    return new Promise((resolve,reject)=>{
      const id=++this.next, timer=setTimeout(()=>reject(Error(`CDP timeout ${method}`)),120000);
      this.pending.set(id,{resolve,reject,timer});this.socket.send(JSON.stringify({id,method,params,...(sessionId?{sessionId}:{})}));
    });
  }
}
function png(rgba,width,height) {
  const chunk=(name,data)=>{
    const body=Buffer.concat([Buffer.from(name),data]);let crc=~0;
    if(!zlib.crc32)for(const b of body){crc^=b;for(let k=0;k<8;k++)crc=crc&1?(crc>>>1)^0xedb88320:crc>>>1;}
    const out=Buffer.alloc(body.length+8);out.writeUInt32BE(data.length);body.copy(out,4);out.writeUInt32BE(zlib.crc32?.(body)??(~crc>>>0),body.length+4);return out;
  };
  const header=Buffer.alloc(13);header.writeUInt32BE(width);header.writeUInt32BE(height,4);header[8]=8;header[9]=6;
  const rows=Buffer.concat(Array.from({length:height},(_,y)=>Buffer.concat([Buffer.from([0]),rgba.subarray(y*width*4,(y+1)*width*4)])));
  return Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),chunk('IHDR',header),chunk('IDAT',zlib.deflateSync(rows,{level:1})),chunk('IEND',Buffer.alloc(0))]);
}
// This observer only appends copies to the ordinary frame encoder. No field shader is replaced.
const pageObserver = `
  globalThis.__devices=[];globalThis.__buffers={};globalThis.__faults=[];
  // The inspection supplies the page's frame opportunities from one RAF loop.
  globalThis.__requestCaptureFrame=window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame=()=>-1;
  const request=GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice=async function(...args){
    const d=await request.apply(this,args);__devices.push(d);
    globalThis.__deviceLoss=null;
    d.lost.then(info=>{
      if(d===__devices.at(-1))globalThis.__deviceLoss=info.reason+' '+info.message;
    });
    d.addEventListener('uncapturederror',e=>__faults.push(String(e.error.message)));
    return d;
  };
`;
const observer = pageObserver+`
  const create=GPUDevice.prototype.createBuffer;
  GPUDevice.prototype.createBuffer=function(desc){
    if(['sea parameters','interaction sample settings','foam settings','surf field settings'].includes(desc.label))desc={...desc,usage:desc.usage|GPUBufferUsage.COPY_SRC};
    const b=create.call(this,desc);
    if(desc.label?.startsWith('sea ')||desc.label?.startsWith('interaction ')||desc.label?.startsWith('foam ')||['surf field cache','surf field settings','water surface vertices'].includes(desc.label))__buffers[desc.label]=b;
    return b;
  };
  globalThis.__readFoam=async(points=[])=>{
    const device=__devices.at(-1), commands=device.createCommandEncoder();
    const stages=['foam settings','foam endpoints',...(points.length?['foam transport']:[])].map(name=>{
      const source=__buffers[name];
      if(!source)throw Error('missing submitted '+name);
      const stage=device.createBuffer({size:source.size,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
      commands.copyBufferToBuffer(source,0,stage,0,source.size);
      return stage;
    });
    device.queue.submit([commands.finish()]);
    const [settings,state,transport]=await Promise.all(stages.map(async stage=>{
      await stage.mapAsync(GPUMapMode.READ);
      const bytes=stage.getMappedRange().slice(0);
      stage.unmap();stage.destroy();
      return bytes;
    }));
    const bank=new Uint32Array(settings,64,4)[1];
    const stride=256;
    const side=new Uint32Array(settings,settings.byteLength-32,1)[0];
    const cells=new Float32Array(state);
    let cover=0,peak=0,filmCells=0;
    for(let z=0;z<side;z++){
      for(let x=0;x<side;x++){
        const at=4*(2*bank*stride*stride+z*stride+x);
        const film=cells[at+1]+cells[at+2];
        cover+=film;
        peak=Math.max(peak,film);
        filmCells+=Number(film>0.01);
      }
    }
    const dt=new Float32Array(settings,80,1)[0];
    const parcels = dt>0 ? points.map(([x,z]) => {
      const [ox,oz] = new Int32Array(settings,0,2);
      const ix=Math.floor(x/0.25)-ox, iz=Math.floor(z/0.25)-oz;
      if(ix<0||ix>=side||iz<0||iz>=side)throw Error('point outside submitted fine foam window');
      const state=new Float32Array(transport,(iz*stride+ix)*32,8);
      return {point:[x,z],speed:[state[4]*0.25/dt,state[5]*0.25/dt],film:state[1]+state[2]};
    }) : [];
    return {mean:side>0 ? cover/(side*side) : 0,peak,filmCells,parcels};
  };
  const wakeWitnesses=new Map();
  globalThis.__readWake=async(tick,points=[],hull=null,footfall=null)=>{
    const device=__devices.at(-1), commands=device.createCommandEncoder();
    const stages=['interaction sample settings','interaction wave endpoints'].map(name=>{
      const source=__buffers[name];
      if(!source)throw Error('missing submitted '+name);
      const buffer=device.createBuffer({size:source.size,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
      commands.copyBufferToBuffer(source,0,buffer,0,source.size);return buffer;
    });
    device.queue.submit([commands.finish()]);
    const [settings,state]=await Promise.all(stages.map(async buffer=>{
      await buffer.mapAsync(GPUMapMode.READ);
      const bytes=buffer.getMappedRange().slice(0);buffer.unmap();buffer.destroy();return bytes;
    }));
    const rows=new Float32Array(settings),bases=new Uint32Array(settings,80,4);
    const cells=new Float32Array(state);
    const interpolate=([x,z])=>[2,3].reduce((sum,plane)=>{
      const cx=(x-rows[plane*4])/rows[plane*4+2],cz=(z-rows[plane*4+1])/rows[plane*4+2];
      if(cx<0||cz<0||cx>=255||cz>=255)return sum;
      const i=2*(bases[plane]+Math.floor(cz)*256+Math.floor(cx));
      const fx=cx%1,fz=cz%1;
      const a=cells[i]+fx*(cells[i+2]-cells[i]);
      const b=cells[i+512]+fx*(cells[i+514]-cells[i+512]);
      return sum+a+fz*(b-a);
    },0);
    wakeWitnesses.set(tick,interpolate);
    while(wakeWitnesses.size>4)wakeWitnesses.delete(wakeWitnesses.keys().next().value);
    let radialMoment=0,nearEnergy=0,outsideHull=0;
    const peak=[2,3].map(plane=>{
      let value=0;
      for(let cell=0;cell<256*256;cell++){
        const height=cells[2*(bases[plane]+cell)];
        value=Math.max(value,Math.abs(height));
        if(plane===2&&hull){
          const x=rows[8]+(cell%256)*rows[10]-hull[0];
          const z=rows[9]+Math.floor(cell/256)*rows[10]-hull[1];
          if(x*x+z*z>36)outsideHull=Math.max(outsideHull,Math.abs(height));
        }
        if(plane===2&&points.length){
          const x=rows[8]+(cell%256)*rows[10]-points[0][0];
          const z=rows[9]+Math.floor(cell/256)*rows[10]-points[0][1];
          radialMoment+=(x*x+z*z)*height*height;
          nearEnergy+=height*height;
        }
      }
      return value;
    });
    let fine=null;
    if(footfall){
      const [x,z,sill]=footfall;
      const [ox,oz,spacing]=new Float32Array(settings,112,4);
      const base=new Uint32Array(settings,144,4)[1];
      const at=([x,z])=>[Math.round((x-ox)/spacing),Math.round((z-oz)/spacing)];
      const [right]=at([149.35,66.35]);
      if(!(right>0&&right<255))throw Error('receiving puddle is outside the fine witness window');
      if(new Float32Array(settings,128,4)[2]!==1)throw Error('no submitted fine level');
      let source=0,front=0,beyond=0,beyondPotential=0;
      for(let index=0;index<256*256;index++){
        const px=ox+(index%256)*spacing,pz=oz+Math.floor(index/256)*spacing;
        const height=Math.abs(cells[2*(base+index)]),potential=Math.abs(cells[2*(base+index)+1]);
        const radius=Math.hypot(px-x,pz-z);
        if(radius<0.12)source=Math.max(source,height);
        if(radius>0.22&&radius<0.43)front=Math.max(front,height);
        if(px>sill){
          beyond=Math.max(beyond,height);
          beyondPotential=Math.max(beyondPotential,potential);
        }
      }
      fine={source,front,beyond,beyondPotential,origin:[ox,oz],spacing,right};
    }
    return {tick,peak,heights:points.map(interpolate),outsideHull,radius:nearEnergy>0?Math.sqrt(radialMoment/nearEnergy):0,fine};
  };
  globalThis.__checkWakeSample=([tick,used,requested,x,z,height])=>{
    const sample=wakeWitnesses.get(tick);
    if(!sample||used!==requested)return null;
    return {tick,x,z,height,expected:sample([x,z])};
  };
  globalThis.__rainPasses=0;
  const begin=GPUCommandEncoder.prototype.beginComputePass;
  GPUCommandEncoder.prototype.beginComputePass=function(desc){
    if(desc?.label?.includes('sea long waves'))this.__sea=true;
    if(desc?.label?.endsWith('rain bands'))globalThis.__rainPasses++;
    return begin.call(this,desc);
  };
  const finish=GPUCommandEncoder.prototype.finish;
  GPUCommandEncoder.prototype.finish=function(...args){
    if(globalThis.__probeNext&&this.__sea){
      __probeNext=false;globalThis.__readbacks=[];
      for(const name of ['sea parameters','sea long field','sea cascades']){
        const src=__buffers[name],d=__devices.at(-1);
        const b=d.createBuffer({size:src.size,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        this.copyBufferToBuffer(src,0,b,0,src.size);__readbacks.push(b);
      }
    }
    return finish.apply(this,args);
  };
  globalThis.__readFields=async()=>{
    const result=[];
    for(const [i,b] of __readbacks.entries()){
      await b.mapAsync(GPUMapMode.READ);const a=new Float32Array(b.getMappedRange());
      if(i===0)result.push(Array.from(a));
      else if(i===1)result.push(Array.from({length:64},(_,j)=>{
        const level=j%8,pixel=(j*4051+137)%16384;
        return {level,pixel,value:Array.from(a.slice((4096+level*16384+pixel)*12,(4096+level*16384+pixel)*12+12))};
      }));
      else result.push(Array.from({length:3},(_,band)=>Array.from({length:32},(_,j)=>{
        const pixel=(j*4051+137)%65536;return Array.from(a.slice((band*65536+pixel)*12,(band*65536+pixel)*12+12));
      })));
      b.unmap();b.destroy();
    }
    return result;
  };
`;
const islandObserver = `
  globalThis.__island = {draws:[], layouts:new WeakMap(), pipelines:new WeakMap()};
  function wrap(proto,name,observe){
    const original=proto[name];
    proto[name]=function(...args){
      const result=original.apply(this,args);
      observe.call(this,result,...args);
      return result;
    };
  }
  wrap(GPUDevice.prototype,'createShaderModule',(shader,d)=>{
    if(d.label==='water surface')__island.source=d.code;
  });
  __island.surfTextures=[];
  __island.rainTextures=[];
  wrap(GPUDevice.prototype,'createTexture',(_,d)=>{
    if(['surf lags','surf exposures','breaker section','surf bed pyramid'].includes(d.label))__island.surfTextures.push(d);
    if(['sea filtered fields','rain canopy and depth response','rain bands'].includes(d.label))__island.rainTextures.push(d);
  });
  wrap(GPUDevice.prototype,'createComputePipeline',(_,d)=>{
    if(d.label==='surf field cache')__island.surfEntries=__island.pipelines.get(d.layout).flatMap(layout=>__island.layouts.get(layout)??[]);
  });
  wrap(GPUDevice.prototype,'createBindGroupLayout',(layout,d)=>{
    __island.layouts.set(layout,d.entries);
    if(d.label==='water field')__island.fieldLayout=d.entries;
  });
  wrap(GPUDevice.prototype,'createPipelineLayout',(layout,d)=>__island.pipelines.set(layout,d.bindGroupLayouts));
  wrap(GPUDevice.prototype,'createBindGroup',(group,d)=>{
    if(d.label==='water field')__island.bindings=d.entries;
    if(d.label==='standing film field')__island.filmBindings=d.entries;
  });
  wrap(GPUDevice.prototype,'createRenderPipeline',(pipeline,d)=>{
    const entries=()=>__island.pipelines.get(d.layout)?.flatMap(layout=>__island.layouts.get(layout)??[])??[];
    if(d.label==='prepared opaque synthetic role')__island.forwardEntries=entries();
    if(d.label==='shore film')__island.filmEntries=entries();
    if(d.label!=='water surface')return;
    __island.surface=pipeline;
    __island.surfaceEntries=__island.pipelines.get(d.layout).flatMap(layout=>__island.layouts.get(layout)??[]);
  });
  wrap(GPURenderPassEncoder.prototype,'setPipeline',function(_,pipeline){this.__water=pipeline===__island.surface;});
  wrap(GPURenderPassEncoder.prototype,'draw',function(_,count,instances,first){
    if(this.__water)__island.draws.push([first,count]);
  });
  __island.yardDraws=[];
  wrap(GPURenderPassEncoder.prototype,'setIndexBuffer',function(_,buffer){
    this.__yardIndices=buffer.label==='water hollows tile indices';
  });
  wrap(GPURenderPassEncoder.prototype,'drawIndexed',function(_,count,instances,first){
    if(this.__water)__island.draws.push([first,count]);
    if(this.__water&&this.__yardIndices)__island.yardDraws.push(count);
  });
`;

async function inspectChannelRipples(evaluate) {
  // Isolate a marker wave with the actual departure functions and map used
  // by the WebGPU surface. The Metal probe fits it to submitted depth.
  const windows=[0,0.4,0.8,1,1.8,1.95,2.8,3.8,3.95,5,7.95,59.95,279.95];
  const samples=await evaluate(`(async()=>{
    const d=__devices.at(-1), source=__island.source;
    const start=source.indexOf('fn cascade_departure');
    const end=source.indexOf('// Two readings',start);
    const departure=source.slice(start,end);
    if (start<0 || end<0 || !source.includes('cascade_motion(input.rest, row.current') ||
        !source.includes('cascade_motion(point, row.current, row.track, water.carriage.w, water.carriage.y)')) {
      throw Error('submitted vertex and fragment carriage functions unavailable');
    }
    const map=('const BODY_LIMIT'+source.split('const BODY_LIMIT')[1].split('fn surface_body')[0])
      .replace('WATER_MAP_GROUP = 3u','WATER_MAP_GROUP = 0u');
    const starts=${JSON.stringify(windows)};
    const count=starts.length*5;
    const size=count*16;
    const code=departure+map+\`
      @group(0) @binding(0) var<storage, read_write> drift: array<vec4<f32>>;

      fn chart_motion(place: vec2<f32>, seconds: f32) -> CascadeMotion {
        let row = map_sample(place);
        let current = row.row.water.yz;
        return cascade_motion(place, current, map_wave_track(place, row.body, current), seconds, 4.0);
      }

      @compute @workgroup_size(1)
      fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
        let index = id.x;
        let windows = array<f32, \${starts.length}>(\${starts.map(t=>t.toFixed(2)).join(',')});
        let reach = index % 5u;
        let start = windows[index / 5u];
        let end = start + 0.2;
        let k = 0.7853981634;
        let omega = sqrt(9.81 * k);
        var before: f32;
        var after: f32;
        var gradient = 1.0;
        var track: f32;
        var speed: f32;
        if reach < 3u {
            speed = array<f32, 3>(0.0, 0.5, 1.5)[reach];
            let point = vec2(11.0, -3.0);
            let current = vec2(speed, 0.0);
            before = cascade_motion(point, current, vec4(0.0), start, 4.0).departure.x;
            after = cascade_motion(point, current, vec4(0.0), end, 4.0).departure.x;
        } else {
            let point = vec2(select(228.0, 256.0, reach == 4u), 5.0);
            let row = map_sample(point);
            speed = row.row.water.y;
            track = map_wave_track(point, row.body, row.row.water.yz).w;
            before = chart_motion(point, start).departure.x;
            after = chart_motion(point, end).departure.x;
            let left = chart_motion(point - vec2(0.1, 0.0), 0.0).departure.x;
            let right = chart_motion(point + vec2(0.1, 0.0), 0.0).departure.x;
            gradient = (right - left) / 0.2;
        }
        let delta = k * (after - before) - omega * (end - start);
        drift[index] = vec4(atan2(sin(delta), cos(delta)), gradient, speed, track);
      }
    \`;
    const module=d.createShaderModule({code});
    const layout=d.createBindGroupLayout({entries:[
      {binding:0,visibility:GPUShaderStage.COMPUTE,buffer:{type:'storage'}},
      {binding:5,visibility:GPUShaderStage.COMPUTE,texture:{sampleType:'unfilterable-float',viewDimension:'2d-array'}},
      {binding:6,visibility:GPUShaderStage.COMPUTE,buffer:{type:'uniform'}}
    ]});
    const pipe=await d.createComputePipelineAsync({layout:d.createPipelineLayout({bindGroupLayouts:[layout]}),
      compute:{module,entryPoint:'probe'}});
    const storage=d.createBuffer({size,usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC});
    const staging=d.createBuffer({size,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
    const group=d.createBindGroup({layout,entries:[{binding:0,resource:{buffer:storage}},
      ...__island.bindings.filter(e=>e.binding===5||e.binding===6)]});
    const enc=d.createCommandEncoder(), pass=enc.beginComputePass();
    pass.setPipeline(pipe);pass.setBindGroup(0,group);pass.dispatchWorkgroups(count);pass.end();
    enc.copyBufferToBuffer(storage,0,staging,0,size);d.queue.submit([enc.finish()]);
    await staging.mapAsync(GPUMapMode.READ);
    const phases=Array.from(new Float32Array(staging.getMappedRange()));
    staging.unmap();staging.destroy();storage.destroy();
    return {phases,departure,map};
  })()`);
  const k=2*Math.PI/8, duration=0.2;
  const rows=windows.map((start,i)=>{
    const still=samples.phases[i*20];
    assert(Math.abs(still+Math.sqrt(9.81*k)*duration)<0.001,'incorrect still marker phase');
    const reaches=Array.from({length:5},(_,j)=>{
      const [phase,gradient,expected,track]=samples.phases.slice(i*20+j*4,i*20+j*4+4);
      const speed=(still-phase)/(k*duration*gradient);
      if(j>=3)assert(track===1&&gradient>0&&expected>0,'live chart phase track unavailable');
      assert(Math.abs(speed-expected)<(j>=3?0.065:0.02),'browser ripple reversed or drifted: '+JSON.stringify({start,j,speed,expected}));
      return {speed,expected,phase,gradient,track};
    });
    assert(reaches[4].speed>reaches[3].speed+0.6,'live chart narrows did not carry the marker faster');
    return {start,duration,reaches};
  });
  return {source_sha256:hash(samples.departure+samples.map),rows};
}

async function inspectIsland(evaluate, result) {
  const rustc=execFileSync('rustup',['which','--toolchain',CHANNEL,'rustc'],{encoding:'utf8'}).trim();
  const oracle=JSON.parse(execFileSync('rustup',['run',CHANNEL,'cargo','run','--quiet','--release',
    '--locked','--offline','-p','water-scene','--example','map_oracle'],{
    maxBuffer:8<<20,env:{...process.env,PATH:path.dirname(rustc)+path.delimiter+process.env.PATH,RUSTC_WRAPPER:''}
  }));
  const probe=await fs.readFile('crates/thrum-water/tests/map_probe.wgsl','utf8');
  const report=await evaluate(`(async()=>{
    const d=__devices.at(-1);
    const entries=__island.surfaceEntries;
    const limits={};
    for(const name of ['maxSampledTexturesPerShaderStage','maxStorageTexturesPerShaderStage',
      'maxStorageBuffersPerShaderStage','maxUniformBuffersPerShaderStage','maxTextureArrayLayers',
      'maxTextureDimension2D'])limits[name]=d.limits[name];
    const stages=[GPUShaderStage.VERTEX,GPUShaderStage.FRAGMENT].map(stage=>{
      const used=entries.filter(e=>e.visibility&stage);
      return {sampled:used.filter(e=>e.texture).length,
        storageFormats:used.filter(e=>e.storageTexture).map(e=>e.storageTexture.format),
        storageBuffers:used.filter(e=>e.buffer&&e.buffer.type?.includes('storage')).length,
        uniforms:used.filter(e=>e.buffer&&(!e.buffer.type||e.buffer.type==='uniform')).length};
    });
    const points=${JSON.stringify(oracle.points)};
    const code=__island.source.split('const BODY_LIMIT')[1].split('fn surface_body')[0];
    const shader=d.createShaderModule({code:('const BODY_LIMIT'+code).replace('WATER_MAP_GROUP = 3u','WATER_MAP_GROUP = 0u')+
      ${JSON.stringify(probe)}});
    const values=new Float32Array(points.length*8);
    points.forEach(([x,z],i)=>values.set([x,z],i*8));
    const input=d.createBuffer({size:values.byteLength,usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_DST});
    d.queue.writeBuffer(input,0,values);
    const size=points.length*48;
    const output=d.createBuffer({size,usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC});
    const staging=d.createBuffer({size,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
    const binding=GPUShaderStage.COMPUTE;
    const layout=d.createBindGroupLayout({entries:[
      {binding:0,visibility:binding,buffer:{type:'read-only-storage'}},
      {binding:1,visibility:binding,buffer:{type:'storage'}},
      {binding:5,visibility:binding,texture:{sampleType:'unfilterable-float',viewDimension:'2d-array'}},
      {binding:6,visibility:binding,buffer:{type:'uniform'}}
    ]});
    const pipe=await d.createComputePipelineAsync({layout:d.createPipelineLayout({bindGroupLayouts:[layout]}),
      compute:{module:shader,entryPoint:'probe'}});
    const group=d.createBindGroup({layout,entries:[
      {binding:0,resource:{buffer:input}},{binding:1,resource:{buffer:output}},
      ...__island.bindings.filter(e=>e.binding===5||e.binding===6)
    ]});
    const enc=d.createCommandEncoder(), pass=enc.beginComputePass();
    pass.setPipeline(pipe);pass.setBindGroup(0,group);pass.dispatchWorkgroups(Math.ceil(points.length/64));pass.end();
    enc.copyBufferToBuffer(output,0,staging,0,size);d.queue.submit([enc.finish()]);
    await staging.mapAsync(GPUMapMode.READ);
    const answers=Array.from(new Float32Array(staging.getMappedRange()));
    staging.unmap();
    input.destroy();output.destroy();staging.destroy();
    return {answers,stages,limits,draws:__island.draws.slice(-3)};
  })()`);
  const seen=[0,0,0,0], err={bed:0,depth:0,level:0,current:0};
  oracle.expected.forEach(([body,level,bed,depth,current],i)=>{
    const [id,h,bottom,d,cx,cz,hasBed]=report.answers.slice(12*i,12*i+7);
    assert(id===(body??-1),`island map owner at ${oracle.points[i]}: ${id}, expected ${body}`);
    assert(Boolean(hasBed)===(bed!==null),'bed extent differs');
    if(bed!==null)err.bed=Math.max(err.bed,Math.abs(bottom-bed));
    if(body!==null){
      err.level=Math.max(err.level,Math.abs(h-level));
      err.current=Math.max(err.current,Math.abs(cx-current[0]),Math.abs(cz-current[1]));
      if(depth!==null)err.depth=Math.max(err.depth,Math.abs(d-depth));
      else assert(d>1e29,'unbounded water reports finite depth');
    }
    seen[body??3]++;
  });
  assert(seen.every(n=>n>=30)&&oracle.shore_crossings.every(n=>n>=20),'every island shore must be covered');
  assert(Math.max(err.bed,err.depth,err.level)<0.00004&&err.current<0.000004,JSON.stringify(err));
  assert(report.draws.length===3&&report.draws.every((d,i)=>d[1]>0&&d[0]===(i===0?0:report.draws[i-1][0]+report.draws[i-1][1])),'island body draws are absent');
  for(const stage of report.stages) {
    assert(stage.sampled<=Math.min(16,report.limits.maxSampledTexturesPerShaderStage),'sampled texture budget');
    assert(stage.storageFormats.length===0&&stage.storageBuffers===0,'surface must use sampled map data');
    assert(stage.uniforms<=report.limits.maxUniformBuffersPerShaderStage,'uniform budget');
  }
  result.map={scattered:4096,points:oracle.points.length,shore_crossings:oracle.shore_crossings,
    classifications:seen,max_absolute_error:err,...{stages:report.stages,limits:report.limits,draws:report.draws}};
}
async function inspectSurf(evaluate,result,frame) {
  const witness=await evaluate(`(async()=>{
    const device=__devices.at(-1);
    const names=['surf field settings','water surface vertices','surf field cache'];
    const encoder=device.createCommandEncoder();
    const staging=names.map(name=>{
      const source=__buffers[name];
      if(!source)throw Error('missing surf product: '+name);
      const buffer=device.createBuffer({size:source.size,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
      encoder.copyBufferToBuffer(source,0,buffer,0,buffer.size);
      return buffer;
    });
    device.queue.submit([encoder.finish()]);
    const [settings,mesh,cache]=await Promise.all(staging.map(async buffer=>{
      await buffer.mapAsync(GPUMapMode.READ);
      const values=new Float32Array(buffer.getMappedRange().slice(0));
      buffer.unmap();buffer.destroy();return values;
    }));
    const nodes=[],samples=[];
    for(let i=0;i<mesh.length/4;i++){
      const [x,z,spacing,body]=mesh.subarray(i*4,i*4+4);
      const halfWidth=spacing<=0.5?64:spacing===1?80:spacing===2?48:spacing===8?40:32;
      const cacheOffset=i*12;
      if(cache[cacheOffset+3]===0 || (body===0&&Math.max(Math.abs(x),Math.abs(z))>=halfWidth*spacing))continue;
      if(i%6!==0)continue;
      nodes.push(body===0?[x+Math.floor(settings[0]),z+Math.floor(settings[1]),body]:[x,z,body]);
      samples.push(Array.from(cache.subarray(cacheOffset,cacheOffset+3)));
    }
    const entries=__island.surfEntries;
    const limits={};
    for(const name of ['maxSampledTexturesPerShaderStage','maxStorageBuffersPerShaderStage',
      'maxStorageBufferBindingSize','maxTextureArrayLayers','maxTextureDimension2D'])limits[name]=device.limits[name];
    return {nodes,samples,limits,textures:__island.surfTextures,
      layout:{sampled:entries.filter(e=>e.texture).length,storage:entries.filter(e=>e.buffer?.type?.includes('storage')).length},
      storageBytes:__buffers['surf field cache'].size,draws:__island.draws.slice(-3)};
  })()`);
  const {limits,layout,textures,storageBytes,nodes,samples,draws}=witness;
  assert(textures.length===4&&draws.length===3,'surf products or body draws missing');
  assert(layout.sampled<=limits.maxSampledTexturesPerShaderStage&&layout.storage<=limits.maxStorageBuffersPerShaderStage,'surf bindings exceed portable limits');
  assert(storageBytes<=limits.maxStorageBufferBindingSize,'surf field cache exceeds storage limit');
  for(const {size} of textures) {
    const [width,height,layers]=Array.isArray(size)?size:[size.width,size.height,size.depthOrArrayLayers];
    assert(Math.max(width,height)<=limits.maxTextureDimension2D&&layers<=limits.maxTextureArrayLayers,'surf texture exceeds portable limits');
  }
  const rustc=execFileSync('rustup',['which','--toolchain',CHANNEL,'rustc'],{encoding:'utf8'}).trim();
  const time=(frame.tick-1+frame.alpha)/60;
  const oracle=JSON.parse(execFileSync('rustup',['run',CHANNEL,'cargo','run','--quiet','--release',
    '--locked','--offline','-p','water-scene','--example','surf_oracle'],{
    input:JSON.stringify({time,nodes}),maxBuffer:16<<20,
    env:{...process.env,PATH:path.dirname(rustc)+path.delimiter+process.env.PATH,RUSTC_WRAPPER:''}
  }));
  let checked=0,maxError=0,worst=null;
  oracle.answers.forEach((expected,i)=>{
    if(expected===null)return;
    checked++;
    expected.forEach((value,j)=>{
      const error=Math.abs(samples[i][j]-value);
      if(error>maxError){maxError=error;worst={node:nodes[i],component:j,actual:samples[i],expected};}
    });
  });
  result.surf={time,checked,maxError,worst,limits,layout,textures,storageBytes,draws};
  assert(checked>200&&maxError<0.015,`surf field comparison: ${checked} samples, ${maxError} m maximum error`);
}

const log=await fs.open(path.join(output,'command.log'),'w');
const command=spawn('./dev',['scene',example,'--web'],{env:{...process.env,THRUM_SCENE_OUTPUT:sceneOutput,THRUM_SCENE_WEB_CAPTURE:'1'},stdio:['ignore',log.fd,log.fd],detached:true});
let chrome,keepAwake,cdp,sid,failure,motionExport;
const result={mode,command:`./dev scene ${example} --web`,commit:execFileSync('git',['rev-parse','HEAD'],{encoding:'utf8'}).trim(),target:'chrome-webgpu',extent:[width,height],output,frames:[]};
result.dirty_diff_sha256=hash(execFileSync('git',['diff','HEAD']));
result.source_sha256={};
for(const file of ['crates/thrum-app/src/sky.rs','crates/thrum-app/src/sky/browser.rs','crates/thrum-app/web/scene.js','crates/thrum-render/src/runtime.rs','crates/thrum-render/src/runtime/device.rs','examples/water/src/lib.rs','examples/water/src/main.rs','examples/water/examples/field_oracle.rs','scripts/check_water_browser.mjs'])result.source_sha256[file]=hash(await fs.readFile(file));
if(passage){
  for(const name of ['scripts/weather_passage.mjs', replay ? example+'/src/main.rs' : 'examples/water/src/clouds/passage.rs'])
    result.source_sha256[name]=hash(await fs.readFile(name));
}
if(mode==='controls'){
  const witness='scripts/water_overlay_witness.mjs';
  result.source_sha256[witness]=hash(await fs.readFile(witness));
}
if(mode==='under'){
  for(const file of ['crates/thrum-water-model/src/cut.rs','crates/thrum-water/src/underwater.rs','crates/thrum-water/src/underwater.wgsl','crates/thrum-water/src/underwater/cut_gpu.wgsl','crates/thrum-water/src/surface_vertex_geometry.wgsl','examples/water/src/lens_probe.rs','examples/water/examples/lens_oracle.rs','examples/water/assets/meshes/lens-panel.gltf']){
    result.source_sha256[file]=hash(await fs.readFile(file));
  }
  const shortAdmission='crates/thrum-water/src/underwater/short.rs';
  result.source_sha256[shortAdmission]=hash(await fs.readFile(shortAdmission));
}
try {
  const url=await until(async()=>{
    const transcript=await fs.readFile(path.join(output,'command.log'),'utf8');
    if(command.exitCode!==null)throw Error(`scene command exited ${command.exitCode}: ${transcript.slice(-2500)}`);
    return /^SCENE_URL=(\S+)\r?\n/m.exec(transcript)?.[1];
  },'scene URL',600000);
  const wasm=await fs.readFile(path.join(sceneOutput,'web/scene_bg.wasm'));result.wasm=hash(wasm);
  const profile=path.join(output,'chrome-profile');await fs.mkdir(profile);
  const chromeLog=await fs.open(path.join(output,'chrome.log'),'w');
  if(mode==='under-light'||fullRain||rainMotion){
    // Even in headless Chrome, a display power transition can interrupt Metal
    // canvas presentation while this check is switching between fixtures.
    keepAwake=spawn('/usr/bin/caffeinate',['-d','-i','-u','-w',String(process.pid)],{stdio:'ignore'});
    await new Promise((resolve,reject)=>{keepAwake.once('spawn',resolve);keepAwake.once('error',reject);});
  }
  chrome=spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',[`--user-data-dir=${profile}`,'--headless=new','--remote-debugging-port=0','--no-first-run','--no-default-browser-check','--window-size=2560,1600','about:blank'],{stdio:['ignore',chromeLog.fd,chromeLog.fd]});
  const endpoint=await until(async()=>{
    try {
      const active=await fs.readFile(path.join(profile,'DevToolsActivePort'),'utf8');
      const match=/^(\d+)\r?\n(\/devtools\/browser\/[\da-f-]{36})\s*$/i.exec(active);
      return match && `ws://127.0.0.1:${match[1]}${match[2]}`;
    } catch (error) {
      if (error.code==='ENOENT') return null;
      throw error;
    }
  },'Chrome port');
  const socket=new WebSocket(endpoint);await new Promise((r,j)=>{socket.onopen=r;socket.onerror=j;});cdp=new Cdp(socket);
  result.gpu=(await cdp.call('SystemInfo.getInfo')).gpu;result.browser=await cdp.call('Browser.getVersion');
  assert(/Apple M3 Max/.test(JSON.stringify(result.gpu.devices))&&!/swiftshader|software/i.test(JSON.stringify(result.gpu.devices))&&result.gpu.featureStatus.webgpu==='enabled','hardware WebGPU required');
  const {targetId}=await cdp.call('Target.createTarget',{url:'about:blank'});sid=(await cdp.call('Target.attachToTarget',{targetId,flatten:true})).sessionId;
  const evaluate=async expression=>{const r=await cdp.call('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true},sid);if(r.exceptionDetails)throw Error(JSON.stringify(r.exceptionDetails));return r.result.value;};
  const pixels=async expression=>{
    const size=await evaluate(`${expression}.length`),chunks=[];
    const chunkSize=1024*1024;
    for(let offset=0;offset<size;offset+=chunkSize){
      const data=await evaluate(`(()=>{
        const bytes=${expression}.subarray(${offset},${offset+chunkSize});
        if(bytes.toBase64)return bytes.toBase64();
        let text='';
        for(let i=0;i<bytes.length;i+=8192)text+=String.fromCharCode(...bytes.subarray(i,i+8192));
        return btoa(text);
      })()`);
      chunks.push(Buffer.from(data,'base64'));
    }
    return Buffer.concat(chunks);
  };
  await cdp.call('Page.enable',{},sid);await cdp.call('Runtime.enable',{},sid);
  // A tab switch otherwise sends wall time to the ordinary visibility
  // listener in the middle of a fixed-clock recording.
  if((passage&&!measuring)||bankCheck||boatCheck){
    await cdp.call('Emulation.setFocusEmulationEnabled',{enabled:true},sid);
    result.emulatedFocus=true;
  }
  await installWasmReceipt(cdp,sid);
  const surfRoute=mode==='surf'||surfInspection;
  await cdp.call('Page.addScriptToEvaluateOnNewDocument',{source:(measuring?pageObserver:observer)+(mode==='mirror'||fullRain||rainMotion?await mirrorWitness():'')+(surfaceRelative?surfaceEyeObserver:'')+(mode==='controls'||fixedLivePreset||mirrorWind?forcingObserver:'')+(captureScale===null||measuring?'':waterHistoryObserver)+(mode==='controls'?waterOverlayWitness(width,height):'')+(cloudControls?cloudObserver:'')+(cloudReflection?reflectionObserver:'')+(passage?lensClock:(shore||['under','under-light'].includes(mode))?lensObserver:'')+(mode==='under-light'?underLightObserver:'')+(mode==='fall'?fallObserver:'')+(['island','surf','channel','river','river-calm','river-all','fall','rain-puddles','rain-rings','rain-footfall','rain-ground','rain-all','rain-controls'].includes(mode)?islandObserver:'')+`\ndocument.addEventListener('DOMContentLoaded',()=>{document.querySelector('canvas').width=${width};document.querySelector('canvas').height=${height};});`},sid);
  const route=passage?passage.route:shore?'?'+shoreQuery.toString():historyTransitions?'?history=transitions':mirrorRoute??cloudRoute??diveRoute??opticsRoute??(mode==='controls'?'?optics=calm':surfRoute?(handoffCut?'?surf=gale':'?surf=trade'):mode==='foam'?'?foam=calm&speed=6&view=overhead&wake-bodies=1':mode==='wake'?'?wake=calm&speed=6&view=overhead&wake-bodies=1':mode==='bodies'?'?bodies=trade&speed=5':mode==='island'?'?island=trade':mode==='mirror'?'?mirror=calm':mode==='channel'?'?channel=trade':(mode==='river-calm'||mode==='river-all')?'?river=calm':mode==='river'?'?river=trade':mode==='fall'?'?fall=calm':fullRain||rainMotion?'?rain=calm':['rain-puddles','rain-rings','rain-footfall','rain-ground'].includes(mode)?'?rain=calm&rain-mirrors=off':mode==='under'?lensRoute('sea','baseline'):mode==='under-light'?'?under-light-probe=clear-water':mode==='clouds'?'?clouds=fair':'');
  result.route=route;
  if(liveQuarterTurn && !mirrorWind){
    await cdp.call('Page.addScriptToEvaluateOnNewDocument',{source:forcingObserver},sid);
  }
  const navigate=async search=>{
    await cdp.call('Page.navigate',{url:url+search},sid);
    await until(async()=>{
      const state=await evaluate('({search:location.search,ready:!!window.game,status:document.querySelector("#status")?.textContent})');
      if(state.search!==search)return false;
      if(state.status?.includes('could not start'))throw Error(state.status);
      return state.ready;
    },'scene constructed');
    return readWasmReceipt(cdp,sid,url+'scene_bg.wasm',result.wasm,wasm.length);
  };
  result.instantiated_wasm=await navigate(route);
  if(fullRain||rainMotion||['rain-puddles','rain-rings','rain-footfall','rain-ground'].includes(mode))await evaluate("game.edit_control('rain.rate',0)");
  const fixedSurf=surfRoute&&mode!=='realtime';
  const lensClockOrigin=async()=>{
    const {origin}=await until(async()=>{
      const value=await evaluate('__lensClockOrigin');
      return Number.isFinite(value)?{origin:value}:null;
    },'the lens page clock origin');
    return origin;
  };
  let now=(passage||shore||['under','under-light'].includes(mode))?await lensClockOrigin():(fixedSurf||fullRain||mode==='rain-ground'||mode==='fall')?await evaluate('performance.now()'):0;
  const drive=async delta=>{now+=delta;await evaluate(`game.frame(${now})`);};
  if((mode==='fixed'||measuring) && captureScale!==null){
    assert(Number.isInteger(captureScale),'render scale must be a supported integer percent');
    await until(()=>evaluate('game.frame_ready()'),'free render scale slot');
    await evaluate(`game.set_capture_render_scale(${captureScale})`);
    result.requested_scale_percent=captureScale;
  }

  const capture=async(name,delta=1000/120,probe=false,held=false)=>{
    await until(()=>evaluate('game.frame_ready()'),'free frame slot');
    await evaluate('game.begin_capture()');if(probe)await evaluate('__probeNext=true');
    now+=delta;
    const prior=frameInfo(await evaluate('game.frame_info()'));
    const submitted=await until(async()=>{
      if(!await evaluate('game.frame_ready()'))return null;
      const frame=frameInfo(await evaluate(`game.frame(${now});game.frame_info()`));
      assert(frame.generation===prior.generation,`${name}: graphics device changed during the checkpoint`);
      return frame.submission>prior.submission?frame:null;
    },`${name} frame submission`);
    const image=await until(async()=>{
      const state=await evaluate(`(()=>{
        const v=game.capture();
        if(!v)return {omissions:game.capture_omissions(),faults:__faults};
        globalThis.__capturePixels=v.rgba;
        return {image:{identity:v.identity,frame:v.frame,exposure_words:v.exposure_words?Array.from(v.exposure_words):null}};
      })()`);
      assert(!state.omissions,`${name}: the capture omitted the submitted image`);
      assert(!state.faults?.length,`${name}: ${JSON.stringify(state.faults)}`);
      return state.image;
    },`${name} submitted image`);
    await evaluate('game.end_capture()');
    const rgba=await pixels('__capturePixels');
    assert(image.identity.includes('presented=true'),'checkpoint was not the submitted surface frame');
    assert(rgba.length===width*height*4,'capture extent differs');

    const file=name+'.png';await fs.writeFile(path.join(output,file),png(rgba,width,height));
    const info=frameInfo(image.frame);
    if(mode==='fixed' && captureScale!==null)assert(info.render_width===Math.round(width*captureScale/100)
      && info.render_height===Math.round(height*captureScale/100),'captured render scale differs');
    for(const field of ['tick','alpha','submission']){
      if(held&&field==='submission')continue;
      assert(submitted[field]===info[field],`${name}: immediate frame report ${field} differs from submitted output`);
    }
    assert(submitted.generation===Number(/device=(\d+)/.exec(image.identity)[1]),`${name}: frame report generation differs`);
    const record={name,file,...image,...info,frame_report:submitted,sha256_rgba:hash(rgba)};
    if((mode==='river-calm'||mode==='river-all')&&['riffle','pool','ledge'].includes(name))record.water=riverLook(rgba,name);
    if(probe){
      const [params,long,cascades]=await evaluate('__readFields()');
      const anchor=await evaluate('JSON.parse(game.controls_json()).controls.filter(c=>c.key.startsWith("camera.")).map(c=>[c.key,c.value])');
      const controls=Object.fromEntries(anchor),h=controls['camera.height'],bearing=controls['camera.bearing']*Math.PI/180;
      const radius=24+(h-2)*16/38,eye=[Math.fround(132-Math.sin(bearing)*radius),Math.fround(32+Math.cos(bearing)*radius)];
      const points=long.map(({level,pixel})=>{const p=params.slice(12+level*4,16+level*4);return [eye[0]+p[0]+(pixel%128+0.5)*p[2],eye[1]+p[1]+(Math.floor(pixel/128)+0.5)*p[2],p[3]];});
      const time=Math.max(0,(info.tick-1+info.alpha)*(1/60));
      const oracle=JSON.parse(execFileSync('target/release/examples/field_oracle',[],{input:JSON.stringify({time,long:points}),maxBuffer:8<<20}));
      let height=0,slope=0;const bands=[0,0,0];
      long.forEach(({value},i)=>{height=Math.max(height,Math.abs(value[1]-oracle.long[i].displacement[1]));for(let a=0;a<2;a++)slope=Math.max(slope,Math.abs(value[4+a]-oracle.long[i].slope[a]));});
      cascades.forEach((samples,b)=>samples.forEach((value,i)=>{for(let a=0;a<3;a++)for(const [offset,key]of [[0,'displacement'],[8,'velocity']])bands[b]=Math.max(bands[b],Math.abs(value[offset+a]-oracle.cascades[b].samples[i][key][a])/oracle.cascades[b].rms);}));
      record.fields={time,height,slope,cascade_error_per_rms:bands,long_points:points.length,cascade_points_per_band:32,clock_word:params[0]};
      assert(height<0.002&&slope<0.002,`long field mismatch ${JSON.stringify(record.fields)}`);
      assert(bands.every(v=>v<0.0004),`cascade mismatch ${JSON.stringify(record.fields)}`);
    }
    result.frames.push(record);return record;
  };
  // The host stops polling on device loss. A frame slot can never open
  // then. Keep the error and the pipeline name at opposite ends of the
  // Dawn diagnostic, without embedding the generated MSL in the report.
  const warmReady=()=>evaluate(`(()=>{
    if(game.frame_ready())return true;
    const lost=globalThis.__deviceLoss;
    if(lost){
      throw Error('Graphics device unavailable: '+(lost.length<=800?lost:lost.slice(0,240)+' … '+lost.slice(-540)));
    }
    return false;
  })()`);
  if(replay) await applyReplayEdit(evaluate, replay.edits[0], now);
  for(let i=0;i<8;i++){
    await until(warmReady,'warm frame slot');
    await drive(i===0||passage||bank||boat||mode==='under'?0:1000/120);
    await delay(30);
  }
  if(replay||bank) await until(async()=>{
    if(!await warmReady())return false;
    const status=await evaluate(`game.frame(${now});game.report()`);
    if(status.includes('Asset load failed'))throw Error(status);
    return /^Cooked generation [0-9]+ drawn/.test(status);
  }, 'first view of the player route');
  let surfClockOrigin;
  if(fixedSurf){
    await until(async()=>{
      const status=await evaluate(`game.frame(${now});game.report()`);
      return /^Cooked generation [0-9]+ drawn/.test(status);
    },'cooked surf drawn');
    const anchor=await capture('surf-clock-anchor',0);
    surfClockOrigin=now-anchor.observation*1000;
  }
  if(measuring){
    await measurePassage({passage,now,evaluate,result,frameInfo});
  } else if(passage){
    motionExport=await openMotionExport(new URL(url).origin,width*height*4);
    await capturePassage({passage,now,evaluate,output,result,frameInfo,motionExport,hash});
  } else if(boatCheck){
    const start=now;
    const stepNs=16_666_667;
    result.scene=boat;
    const checkpoints=JSON.parse(await fs.readFile(new URL('../examples/water/tests/fixtures/moving-boat.json',import.meta.url),'utf8'));
    for(const tick of checkpoints){
      const image=await capture('boat-'+tick,start+tick*stepNs/1e6-now);
      assert(image.tick===tick && Math.round(image.observation*1e9)===tick*stepNs && image.alpha<1e-6,
        `boat expected tick ${tick}, got ${image.frame}`);
      const [x,y,quality,eyeRain,cloudStreaks,uploaded,parcels,streaks,splashes,rings,fine,coarse,
        movingStreaks,movingSplashes,intercepted]=await evaluate('waterBoatFrame()');
      assert(x>0 && y>0 && parcels>0 && uploaded>0 && cloudStreaks===0,'front must yield the streak pass');
      image.weather={x,y,quality,eyeRain,cloudStreaks,uploaded,parcels};
      image.rain={streaks,splashes,rings,fine,coarse,movingStreaks,movingSplashes,intercepted};
      if(tick===0) assert(streaks+splashes+rings===0,'unreleased rain on the deck');
      if([124,358].includes(tick)){
        assert(eyeRain>0 && movingStreaks>0 && movingSplashes>0 && intercepted>0,'missing boat contacts');
        assert(splashes>movingSplashes && rings>0 && fine+coarse>0,'missing lake impacts');
      }
    }
  } else if(bankCheck){
    // One callback reads the two reports for this submitted image before the clock moves.
    const start=now;
    const stepNs=16_666_667;
    const checkpoints=JSON.parse(await fs.readFile(new URL('../examples/water/tests/fixtures/slanted-shelter.json',import.meta.url),'utf8'));
    for(const tick of checkpoints){
      const image=await capture('bank-'+tick,start+tick*stepNs/1e6-now);
      assert(image.tick===tick,`bank requested tick ${tick}, got ${image.tick}`);
      assert(Math.round(image.observation*1e9)===tick*stepNs && image.alpha<1e-6,
        `bank clock changed at tick ${tick}: ${image.frame}`);
      const [x,y,quality,eyeRain,cloudStreaks,uploaded,parcels,streaks,splashes,rings,fine,coarse,
        incident,roofs,walls,puddles,lake,balance]=await evaluate('waterBankFrame()');
      assert(x>0 && y>0 && parcels>0 && uploaded>0 && cloudStreaks===0,'front must yield the streak pass');
      assert(Math.abs(balance)<1e-9,'rain account did not close');
      image.weather={x,y,quality,eyeRain,cloudStreaks,uploaded,parcels};
      image.rain={streaks,splashes,rings,fine,coarse,incident,roofs,walls,puddles,lake,balance};
    }
    const rain=result.frames.map(f=>f.rain);
    for(const dry of [rain[0],rain.at(-1)])
      assert(dry.streaks===0 && dry.splashes===0 && dry.rings===0,'onset and clearing must bracket local impacts');
    assert(rain.some(r=>r.roofs>0 && r.walls>0 && r.puddles>0 && r.lake>0 &&
      r.streaks>0 && r.splashes>0 && r.rings>0 && r.fine+r.coarse>0),'no coupled shower across the bank');
    assert(result.frames.some(f=>f.weather.eyeRain>0),'no visible cloud shower');
  } else if(mode==='controls'){
    const declaration=await evaluate("JSON.parse(game.controls_json()).controls");
    const keys=['wind.preset','wind.speed','wind.direction','swell.height','swell.period','swell.direction','sea.stage','sky.solar_time','water.overlay'];
    result.controls=keys.map(key=>declaration.find(control=>control.key===key));
    assert(result.controls.every(Boolean),'typed open-sea declarations are missing');
    const uploads=async()=>await evaluate('__forcingUploads.length');
    const apply=async(name,edit)=>{
      const before=await uploads();
      await evaluate(edit);
      await until(async()=>{
        if(await evaluate('game.frame_ready()'))await drive(1000/60);
        return await uploads()>before;
      },`prepared and submitted ${name}`,5000);
      return {name,uploads:await uploads()};
    };
    result.forcing=[];
    for(const name of ['breeze','trade','strong','gale','calm']){
      result.forcing.push(await apply(name,`game.edit_control('wind.preset', ${JSON.stringify(name)})`));
      const actual=await evaluate("JSON.parse(game.controls_json()).controls.find(c=>c.key==='wind.preset').value");
      assert(actual===name,`selected preset ${name} was reported as ${actual}`);
    }
    result.forcing.push(await apply('multi-key file',`(()=>{
      const refusal=game.apply_params('{"wind.preset":"strong","sea.stage":0.5,"sky.solar_time":12}');
      if(refusal)throw Error(refusal);
    })()`));
    result.forcing.push(await apply('custom wind',`game.edit_control('wind.speed', 15)`));
    assert(await evaluate("JSON.parse(game.controls_json()).controls.find(c=>c.key==='wind.preset').value")==='custom',
      'a changed physical slider should select custom');
    await capture('live-open-sea');
    await navigate('?optics=trade');
    now=0;
    for(let i=0;i<8;i++){
      await until(()=>evaluate('game.frame_ready()'),'held overlay frame slot');
      await drive(0);
    }
    const overlayShot=async(name,field)=>{
      const edited=field===null||await evaluate(`game.edit_control('water.overlay',${JSON.stringify(field)})`);
      assert(edited,`could not select the ${field} overlay`);
      await evaluate('__armWaterOverlay()');
      const frame=await capture(`field-${name}`,0,false,true);
      const witness=await evaluate('__readWaterOverlay()');
      frame.overlay=witness;
      const enabled=field==='height';
      assert(witness.draws===Number(enabled),`${name}: unexpected field overlay pass count`);
      const [reconstructed,...history]=witness.reconstructed;
      const [display,...afterHistory]=witness.display;
      assert((reconstructed!==display)===enabled,`${name}: field overlay display input did not match its enabled state`);
      assert(history.every((digest,i)=>digest===afterHistory[i]),`${name}: the overlay changed TAAU history`);
      return frame;
    };
    const before=await overlayShot('before',null);
    const middle=await overlayShot('enabled','height');
    const after=await overlayShot('restored','off');
    for(const [prior,frame] of [[before,middle],[middle,after]]){
      assert(frame.tick===prior.tick && frame.alpha===prior.alpha &&
        frame.submission===prior.submission+1 && frame.history_previous===prior.history_current,
        'field overlay edits must preserve the held view and its submitted history');
    }
    assert(before.sha256_rgba!==middle.sha256_rgba && middle.sha256_rgba!==after.sha256_rgba,
      'the overlay must visibly reach the submitted frame');
    const lakeWitness=()=>evaluate("game.report();globalThis.waterLakeForcing??null");
    const lakeControls=()=>evaluate("JSON.parse(game.controls_json()).controls");
    const windKeys=keys.slice(1,6);
    const physical=controls=>windKeys.map(key=>controls.find(control=>control.key===key).value);
    const lakeEndpoint=async(previous,name)=>{
      let witness;
      try{
        await until(async()=>{
          if(await evaluate('game.frame_ready()'))await drive(1000/60);
          witness=await lakeWitness();
          return witness?.[0]>previous;
        },`submitted high-lake ${name}`,12000);
      }catch(error){
        result.lake_diagnostic=await evaluate("({frame:game.frame_info(),status:game.report(),witness:globalThis.waterLakeForcing??null,faults:__faults,uploads:__forcingUploads})");
        result.lake_diagnostic.console=cdp.faults;
        throw error;
      }
      return witness;
    };
    const lakeStartup={};
    result.high_lake=[];
    for(const name of ['trade','strong']){
      const search=`?dive=${name}&location=lake-high-stage`;
      await navigate(search);
      now=0;
      const witness=await lakeEndpoint(-1,`${name} startup`);
      assert(witness[0]===0,JSON.stringify({name,witness}));
      const controls=await lakeControls();
      lakeStartup[name]={witness,physical:physical(controls)};
      result.high_lake.push({name,action:'startup',witness});
      result.high_lake_controls=controls.filter(control=>[...keys,'lake.stage'].includes(control.key));
    }
    assert(JSON.stringify(lakeStartup.trade.physical)===JSON.stringify(lakeStartup.strong.physical),
      'Trade and Strong must have identical high-lake control values');
    assert([0.006,0.0042,0.0031].every((power,i)=>Math.abs(power-lakeStartup.trade.witness[i+1])<1e-14)
      && lakeStartup.trade.witness[5]===1,'Trade lost the authored short-mode powers or unit lake gain');
    assert(lakeStartup.strong.witness[5]>0 && lakeStartup.strong.witness[5]<1
      && lakeStartup.strong.witness.slice(1,4).every((power,i)=>power!==lakeStartup.trade.witness[i+1]),
      'Strong lost the ordinary short-mode powers or fetch-derived lake gain');
    // A cold cooked route can take longer to load than the synthetic frame
    // timestamps since navigation. Start the interactive sequence at its
    // running host clock, with startup already witnessed.
    now=await evaluate(`(()=>{
      const time=performance.now();
      game.set_paused(true,time);
      game.set_paused(false,time);
      return time;
    })()`);
    const selectPreset=async name=>{
      const click=async({x,y})=>{
        for(const [type,buttons] of [['mousePressed',1],['mouseReleased',0]]){
          await cdp.call('Input.dispatchMouseEvent',{type,x,y,button:'left',buttons,clickCount:1},sid);
        }
      };
      const control=await evaluate(`(()=>{
        const select=document.querySelector('#wind-preset');
        select.scrollIntoView({block:'center'});
        window.__presetInteraction=[];
        for(const event of ['mousedown','change'])select.addEventListener(event, e=>{
          window.__presetInteraction.push({event,trusted:e.isTrusted,value:select.value});
        },{once:true});
        const rect=select.getBoundingClientRect();
        return {
          options:Array.from(select.options,option=>option.value),
          x:rect.x+rect.width/2,y:rect.y+rect.height/2,
        };
      })()`);
      assert(JSON.stringify(control.options)===JSON.stringify(['calm','breeze','trade','strong','gale','custom']),
        'the shown wind menu must offer all five presets');
      await click(control);
      const option=await until(()=>evaluate(`(()=>{
        const select=document.querySelector('#wind-preset');
        if(!select.matches(':open'))return null;
        const option=select.options[${control.options.indexOf(name)}];
        const rect=option.getBoundingClientRect();
        return rect.width>0&&rect.height>0 ? {x:rect.x+rect.width/2,y:rect.y+rect.height/2} : null;
      })()`),'open wind menu option');
      await click(option);
      const events=await evaluate('window.__presetInteraction');
      assert(events.some(event=>event.event==='mousedown'&&event.trusted)
        && events.some(event=>event.event==='change'&&event.trusted&&event.value===name),
      JSON.stringify({name,events}));
      return events;
    };
    let revision=0;
    for(const [name,action] of [['trade','click'],['strong','click'],['trade','file'],['strong','file']]){
      let interaction;
      if(action==='click'){
        interaction=await selectPreset(name);
      }else{
        const parameters=JSON.stringify({'wind.preset':name,'wind.speed':13,'lake.stage':2.7,'sea.stage':0.25});
        await evaluate(`(()=>{const refusal=game.apply_params(${JSON.stringify(parameters)});if(refusal)throw Error(refusal)})()`);
      }
      const witness=await lakeEndpoint(revision,`${name} ${action}`);
      assert(JSON.stringify(witness.slice(1))===JSON.stringify(lakeStartup[name].witness.slice(1)),
        JSON.stringify({name,action,witness,startup:lakeStartup[name]}));
      assert(JSON.stringify(physical(await lakeControls()))===JSON.stringify(lakeStartup[name].physical),
        `${name} ${action} changed a high-lake physical value`);
      result.high_lake.push({name,action,witness,interaction});
      revision=witness[0];
    }
    await capture('live-high-lake');
  } else if(mode==='mirror'){
    now=await evaluate('performance.now()');
    result.projections=[];
    for(const [view,height] of [[1,2],[7,10]]){
      await evaluate(`game.edit_control('camera.island',${view});game.edit_control('lake.waves',0);__mirrorRecords.clear();__mirrorFilters=0`);
      await until(async()=>{
        if(!await evaluate('game.frame_ready()'))return false;
        await drive(1000/60);
        const state=await evaluate('({status:game.report(),filters:__mirrorFilters,faults:__faults})');
        assert(!state.faults.length,JSON.stringify(state.faults));
        if(state.status.startsWith('Asset load failed:'))throw Error(state.status);
        return /^Cooked generation [0-9]+ drawn/.test(state.status)&&state.filters>0;
      },'cooked island mirror draw');
      const frame=await capture(`mirror-lake-${height}m`,1000/60);
      const proof=await evaluate(`__probeMirror(12,${height})`);
      const badTexel=proof.cases.find(c=>c.expected.some((value,i)=>value!==c.actual[i]));
      assert(!badTexel,'GPU projection differs from CPU scenery texel '+JSON.stringify(badTexel));
      const badColour=proof.cases.find(c=>c.expectedColourAddress.some((value,i)=>Math.abs(value-c.colourAddress[i])>=0.04));
      assert(!badColour,'sampled mirror colour differs from the CPU projection '+JSON.stringify(badColour));
      const bank=proof.cases.find(c=>c.bank!==null);
      assert(bank&&bank.bank.every(value=>Math.abs(value)<0.00001),
        'the shallow bank fixture was missing or read the off-ray texel at '+height+' m '+JSON.stringify(bank));
      result.projections.push({frame,height,...proof});
    }
  } else if(mode==='clouds'){
    for(const [name,search] of cloudSelection==='matrix' ? cloudMatrix : [['clouds-fixed',route]]){
      if(search!==route){
        result.instantiated_wasm=await navigate(search);
        now=0;
      }
      await until(async()=>{
        if(!await evaluate('game.frame_ready()'))return false;
        await drive(0);
        const status=await evaluate('game.report()');
        if(status.startsWith('Asset load failed:'))throw Error(status);
        return /^Cooked generation [0-9]+ drawn/.test(status);
      },'water scene content drawn');
      const frame=await capture(name,0);
      assert(frame.submission>0,'no submitted water frame');
      frame.route=search;
      frame.faults=await evaluate('__faults');
      assert(frame.faults.length===0,JSON.stringify(frame.faults));
    }
    if(cloudControls){
      const read=()=>evaluate('__readGround()');
      const lighting=()=>evaluate('__readGroundLighting()');
      const settle=async()=>{
        for(let frame=0;frame<12;frame++){
          await until(()=>evaluate('game.frame_ready()'),'held lake stage frame');
          await drive(0);
        }
      };
      const stage=[];
      await evaluate("game.edit_control('sun.elevation',1)");
      for(const level of [0,0.35,1,0]){
        await evaluate(`game.edit_control('lake.stage',${level})`);
        await settle();
        const frame=await capture(`lake-stage-${stage.length}`,0);
        const ground=await read();
        assert(frame.tick===0, 'stage proof must hold the clock');
        assert(ground.lattice.join(',')==='-320,-225,2.5',JSON.stringify(ground));
        assert(Math.abs(ground.surface[0]-(12+level))<1e-5,JSON.stringify({level,ground}));
        const hashes=await lighting();
        // Force an independent refresh at the same Sun and weather tick.
        await evaluate("game.edit_control('sun.elevation',2)");
        await settle();
        await evaluate("game.edit_control('sun.elevation',1)");
        await settle();
        const refreshed=await lighting();
        assert(JSON.stringify(hashes)===JSON.stringify(refreshed),
          JSON.stringify({level,hashes,refreshed}));
        assert(frameInfo(await evaluate('game.frame_info()')).tick===0,'lighting comparison must hold the clock');
        stage.push({level,ground,hashes,refreshed,submission:frame.submission});
      }
      assert(stage[2].ground.surface[2]>stage[0].ground.surface[2], 'raised lake should move the sampled shore');
      assert(JSON.stringify(stage[0].ground.surface)===JSON.stringify(stage[3].ground.surface), 'original lake stage should restore the same ground');
      for(const name of Object.keys(stage[0].hashes)){
        assert(stage[0].hashes[name]!==stage[2].hashes[name],name+' did not respond to the raised lake');
        assert(stage[0].hashes[name]===stage[3].hashes[name],name+' did not return with the lake');
      }
      const sun=[];
      for(const elevation of [-8,60]){
        const sunRoute=route+`&sun-proof=${elevation}`;
        result.instantiated_wasm=await navigate(sunRoute);
        now=0;
        await until(()=>evaluate('game.frame_ready()'), 'Sun probe first frame');
        await drive(0);
        const initial=await read();
        await evaluate(`game.edit_control('sun.elevation',${elevation})`);
        const targetTick=1500;
        let tick=0;
        for(let frame=0;tick<targetTick&&frame<180;frame++){
          await until(()=>evaluate('game.frame_ready()'), 'Sun probe frame slot');
          await drive(tick<targetTick-24?250:1000/120);
          tick=frameInfo(await evaluate('game.frame_info()')).tick;
        }
        assert(tick===targetTick, `Sun probe stopped at tick ${tick}`);
        const frame=await capture(elevation<0?'lake-night':'lake-day',0);
        sun.push({elevation,tick:frame.tick,submission:frame.submission,initial:initial.amount,amount:(await read()).amount});
      }
      assert(sun[0].tick===sun[1].tick && sun[0].tick>1000,JSON.stringify(sun));
      assert(sun[0].initial===sun[1].initial && sun[0].amount>sun[1].amount+0.02,JSON.stringify(sun));
      result.ground_controls={stage,sun};
    }
    if(cloudReflection){
      const reflected=[];
      for(const swap of [false,true]){
        const writes=await evaluate('__reflectionWrites');
        await evaluate(`__setReflectionPaint(${swap})`);
        const frame=await capture(swap?'swapped-mip-zero':'painted-mip-zero',0);
        assert(await evaluate('__reflectionWrites')===writes+1,'reflection probe did not reach the next water pass');
        const rgba=await pixels('__capturePixels');
        reflected.push({swap,frame:frame.frame,left:waterChroma(rgba,0.14,0.36),right:waterChroma(rgba,0.64,0.86)});
        assert(frame.tick===0,'reflection probe must hold camera, waves and weather at tick zero');
      }
      const [a,b]=reflected;
      assert(a.left<a.right&&b.left>b.right&&b.left-a.left>20&&a.right-b.right>20,
        JSON.stringify(reflected));
      result.reflection_only=reflected;
    }
    result.extent=[width,height];
  }else if(mode==='under-light'){
    const sample=async(name,search,parameters)=>{
      result.pending_sample={name,search,parameters};
      if(search!==locationRoute){
        result.instantiated_wasm=await navigate(search);
        now=await lensClockOrigin();
        locationRoute=search;
      }
      const refusal=await evaluate(`game.apply_params(${JSON.stringify(JSON.stringify(parameters))})`);
      assert(!refusal,`${name}: ${refusal}`);
      await until(async()=>{
        const ready=await evaluate('game.frame_ready()');
        if(ready)await drive(1000/60);
        const state=await evaluate(`({
          report:game.report(),frame:game.frame_info(),visibility:document.visibilityState,
          problems:document.querySelector('#problems').textContent,faults:__faults,
        })`);
        result.pending_sample.state={ready,...state};
        assert(!state.problems&&!state.faults.length&&!cdp.faults.length
          &&!state.report.startsWith('Asset load failed:'),
          `${name}: ${JSON.stringify({...state,console:cdp.faults})}`);
        return ready&&/^Cooked generation [0-9]+ drawn/.test(state.report);
      },`${name} scene content drawn`);
      const frame=await capture(name,1000/60);
      delete result.pending_sample;
      return frame;
    };
    let locationRoute=route;
    const field=()=>evaluate("__readUnderLight('Sun-path irradiance field',512,512,13)");
    const shafts=()=>evaluate(`__readUnderLight('underwater Sun shafts',${width},${height},1)`);
    const activePixels=take=>take.extent[0]*take.extent[1];
    const lookingDown={'camera.depth':3,'camera.pitch':-45,'sun.elevation':60};
    // The authored dive craft casts a shadow even in calm water. Use the
    // bare witness for the unblocked zero-remainder check.
    await sample('calm-bed',route,{'camera.station':-6});
    const flat=await field();
    assert(flat.rungs.every(row=>row.deviation===0),'a flat field must be exactly one on each rung');
    const calmMarch=await shafts();
    assert(calmMarch.peak===0,'an unblocked calm march must write zero');
    const trade='?dive=trade&location=sea';
    await sample('trade-bed',trade,lookingDown);
    const initial=await field();
    const tradeMarch=await shafts();
    for(let step=0;step<6;step++){
      await until(()=>evaluate('game.frame_ready()'),'free trade frame',30000);
      await drive(1000/30);
    }
    const later=frameInfo(await evaluate('game.frame_info()'));
    assert(later.tick>0,'the trade field never advanced its fixed tick');
    const moved=await field();
    result.under_light={flat,calmMarch,initial,moved,tradeMarch,later};
    assert(moved.rungs.every(row=>Math.abs(row.mean-1)<0.08),
      `caustics must conserve light on each trade rung: ${JSON.stringify(moved.rungs)}`);
    assert(initial.depthDifference>0.01&&moved.temporal.some(d=>d>0.01),'trade ladder must change over depth and time');
    assert(tradeMarch.positive>0&&tradeMarch.negative>0,'a rippled view must retain both signs of scattered light');
    assert(tradeMarch.wet===activePixels(tradeMarch),'the submerged trade control must march over the full lens');
    const beach='?dive=trade&location=swash';
    await sample('beach-dry-shafts',beach,{'camera.depth':-2,'camera.pitch':-73,'camera.bearing':90,'camera.fov':105,'sun.elevation':60});
    const dryBeach=await shafts();
    assert(dryBeach.dry===activePixels(dryBeach)&&dryBeach.dryWithRadiance===0,'the admitted dry beach must write zero march results');
    await sample('beach-split-shafts',beach,{'camera.depth':0,'camera.pitch':0,'camera.bearing':90,'camera.fov':105,'sun.elevation':60});
    const splitBeach=await shafts();
    assert(splitBeach.dry>0&&splitBeach.wet>0&&splitBeach.dryWithRadiance===0&&splitBeach.peak>0,
      'the split beach must keep dry lanes clear and retain a signed march on the wet side');
    result.under_light.lensMarch={dryBeach,splitBeach,wetSea:tradeMarch};
    await sample('lake-low-sun','?dive=breeze&location=lake',{'camera.depth':1,'camera.pitch':65,'sun.elevation':15});
    result.under_light.lakeMarch=await shafts();
    const stations=[-9,-8.5,-8,-7.5,-7,-6.5,-6,-5.5,-5,-4.5,-4,-17];
    const readBed=async()=>evaluate(`(()=>{
      const center=(Math.floor(${height}/2)*${width}+Math.floor(${width}/2))*4;
      return __capturePixels[center+1];
    })()`);
    const shadowCentre=(clear,blocked)=>{
      const loss=clear.map((value,i)=>value-blocked[i]);
      const peak=Math.max(...loss);
      assert(peak>0.000008&&Math.abs(loss.at(-1))<0.1*peak,`no usable refracted shadow: ${loss}`);
      const weight=loss.map(x=>x>0.5*peak?x:0);
      const sum=weight.reduce((a,b)=>a+b,0);
      assert(sum>1.5*peak,`too few dark shadow stations: ${loss}`);
      return {centre:weight.reduce((a,b,i)=>a+b*stations[i],0)/sum,loss};
    };
    result.under_light.shadowStations={stations,tolerance:0.45};
    result.under_light.shadows=[];
    for(const shift of [0,8,11]){
      const shadowArms={};
      for(const [name,isWater] of [['clear-bed',false],['shadowed-bed',false],['clear-water',true],['shadowed-water',true]]){
        const search=`?under-light-probe=${name}&shadow-window-shift=${shift}`;
        await sample(`${name}-${shift}-start`,search,{'camera.station':stations[0]});
        const values=[];
        for(const [i,x] of stations.entries()){
          await evaluate(`game.edit_control('camera.station',${x})`);
          await until(()=>evaluate('game.frame_ready()'),'free Sun path frame',30000);
          if(isWater){
            await drive(1000/60);
            values.push((await shafts()).center);
          }else{
            await capture(`${name}-${shift}-${i}`,1000/60);
            values.push(await readBed());
          }
        }
        shadowArms[name]=values;
      }
      const bed=shadowCentre(shadowArms['clear-bed'],shadowArms['shadowed-bed']);
      const water=shadowCentre(shadowArms['clear-water'],shadowArms['shadowed-water']);
      result.under_light.shadows.push({shift,shadowArms,bed,water});
      assert(Math.abs(bed.centre-water.centre)<0.45,`bed and volume shadow centres differ: ${bed.centre}, ${water.centre}`);
    }
    await sample('ripple-with-net','?under-light-probe=ripple-with-net',{'camera.station':-6.5});
    const net=await pixels('__capturePixels');
    await sample('ripple-without-net','?under-light-probe=ripple-without-net',{'camera.station':-6.5});
    const even=await pixels('__capturePixels');
    let brighter=0,darker=0;
    for(let i=1;i<net.length;i+=4){
      brighter+=Number(net[i]>even[i]+2);
      darker+=Number(net[i]+2<even[i]);
    }
    result.under_light.receiver={brighter,darker};
    assert(brighter>100&&darker>100,'the shallow receiver must carry the alternating Sun net');
    const full=await sample('meter-default','?under-light-probe=meter',{'camera.station':-6.5});
    const unit=await sample('meter-unit','?under-light-probe=meter-unit',{'camera.station':-6.5});
    const half=await sample('meter-half','?under-light-probe=meter-half',{'camera.station':-6.5});
    const incident=words=>new Float32Array(Uint32Array.of(words[3]).buffer)[0];
    result.under_light.meter={full:full.exposure_words,unit:unit.exposure_words,half:half.exposure_words};
    assert(full.exposure_words&&unit.exposure_words&&half.exposure_words,'missing camera incident-light words');
    assert(full.exposure_words.slice(0,4).every((word,i)=>word===unit.exposure_words[i]),
      'the default and an explicit unit factor must have identical meter words');
    assert(incident(half.exposure_words)===Math.fround(incident(full.exposure_words)*0.5),
      'the physical incident meter must halve the measured light with a half factor');
    result.extent=[width,height];
  }else if(mode==='under'){
    const rustc=execFileSync('rustup',['which','--toolchain',CHANNEL,'rustc'],{encoding:'utf8'}).trim();
    const oracle=JSON.parse(execFileSync('rustup',['run',CHANNEL,'cargo','run','--quiet','--release',
      '--locked','--offline','-p','water-scene','--example','lens_oracle'],{
      env:{...process.env,PATH:path.dirname(rustc)+path.delimiter+process.env.PATH,RUSTC:rustc}
    }));
    assert(oracle.extent.join()===`${width},${height}`,'oracle and browser extents differ');
    result.extent=oracle.extent;
    result.lens={};
    const lensFailures=[];
    const take=async (fixture,arm,targetTick=1)=>{
      const search=lensRoute(fixture,arm);
      const instantiated_wasm=search===route?result.instantiated_wasm:await navigate(search);
      now=await lensClockOrigin();
      await until(async()=>{
        if(!await evaluate('game.frame_ready()'))return false;
        await drive(0);
        const status=await evaluate('game.report()');
        if(status.startsWith('Asset load failed:'))throw Error(status);
        return /^Cooked generation [0-9]+ drawn/.test(status);
      },'lens witness panel drawn');
      for(let tick=1;tick<targetTick;tick++){
        await until(()=>evaluate('game.frame_ready()'),'impact frame slot');
        await drive(oracle.step_ns/1e6);
      }
      await evaluate('__lensPasses={gather:0,cut:0,composition:0}');
      // Water presents between committed states. Tick one at alpha zero
      // gives model time zero, while the initial presentation is a step early.
      const frame=await capture(`${fixture}-${arm}${targetTick===1?'':`-tick-${targetTick}`}`,oracle.step_ns/1e6);
      frame.lens_passes=await evaluate('__lensPasses');
      frame.instantiated_wasm=instantiated_wasm;
      frame.faults=await evaluate('__faults');
      assert(frame.faults.length===0,JSON.stringify(frame.faults));
      assert(!(await evaluate('document.querySelector("#problems").textContent')),'lens page reports a problem');
      assert(Math.abs(frame.tick+frame.alpha-targetTick)<1e-5,`the fixture requires endpoint ${targetTick}: ${frame.frame}`);
      return {frame,rgba:await pixels('__capturePixels')};
    };
    for(const fixture of ['trade','lake','swash','lip','carried-crest','carried-gain','carried-weight','trough-wet']){
      const expected=oracle.cases[fixture];
      assert(expected?.length===width*height,`missing model pixels for ${fixture}`);
      const baseline=await take(fixture,'baseline'),split=await take(fixture,'split');
      const fraction=expected.filter(Boolean).length/expected.length;
      const proof={fraction,checked:0,checkedWet:0,checkedDry:0,obscured:[],wrong:[]};
      result.lens[fixture]=proof;
      const range=fixture==='trough-wet'?[0.1,0.4]:[0.25,0.75];
      assert(fraction>range[0]&&fraction<range[1],`${fixture} camera must have the modelled split`);
      assert(baseline.frame.lens_passes.composition===0,'baseline used lens composition');
      assert(split.frame.lens_passes.composition===1&&split.frame.lens_passes.gather===1&&split.frame.lens_passes.cut===1,'split lens did not cut the mesh and compose the gathered panel');
      for(let y=2;y<height-2;y++)for(let x=1;x<width-1;x++){
        const i=y*width+x,wet=expected[i];
        if([i-1,i+1,i-2*width,i+2*width].some(n=>expected[n]!==wet))continue;
        const ordinary=baseline.rgba[4*i],measured=split.rgba[4*i];
        if(ordinary<40){proof.obscured.push({x,y,ordinary});continue;}
        proof.checked++;
        proof[wet?'checkedWet':'checkedDry']++;
        if((measured<0.85*ordinary)!==wet)proof.wrong.push({x,y,wet,ordinary,measured});
      }
      assert(proof.checkedWet>0&&proof.checkedDry>0,`${fixture} oracle did not cover both sides`);
      if(proof.obscured.length||proof.wrong.length)lensFailures.push(`${fixture}: ${proof.wrong.length} disagreements and ${proof.obscured.length} obscured panel pixels`);
    }
    const dry=await take('sea','dry');
    assert(dry.frame.lens_passes.gather===0&&dry.frame.lens_passes.composition===0,'dry lens encoded underwater work');
    const trough=await take('short-trough','dry'),crest=await take('short-trough','split');
    assert(trough.frame.lens_passes.gather===0&&trough.frame.lens_passes.composition===0,'dry short-wave trough encoded underwater work');
    assert(crest.frame.lens_passes.gather===1&&crest.frame.lens_passes.composition===1,'short-wave crest omitted underwater work');
    // Ordinary surface optics can gather in the mapped fixture. The lens
    // must leave the submitted image unchanged and omit its composition.
    const mappedBase=await take('mapped-trough','dry-baseline');
    const mappedDry=await take('mapped-trough','dry'),mappedWet=await take('mapped-trough','split');
    assert(mappedDry.frame.lens_passes.gather===mappedBase.frame.lens_passes.gather &&
      mappedDry.frame.lens_passes.composition===0 &&
      mappedDry.frame.sha256_rgba===mappedBase.frame.sha256_rgba,'dry mapped trough changed the ordinary optical frame');
    assert(mappedWet.frame.lens_passes.gather===1&&mappedWet.frame.lens_passes.composition===1,'mapped short-wave crest omitted underwater work');
    const tradeDry=await take('trade-admission','dry'),tradeWet=await take('trade-admission','split');
    assert(tradeDry.frame.lens_passes.gather===0&&tradeDry.frame.lens_passes.composition===0,'dry Trade lens encoded underwater work');
    assert(tradeWet.frame.lens_passes.gather===1&&tradeWet.frame.lens_passes.composition===1,'submerged Trade lens omitted underwater work');
    const impactStill=await take('impact','split');
    assert(impactStill.frame.lens_passes.cut===0&&impactStill.frame.lens_passes.composition===0,'the calm lake lens must be dry before the impact');
    const ordinary=await take('impact','baseline',8),impact=await take('impact','split',8);
    let impactPixels=0;
    for(let i=0;i<ordinary.rgba.length;i+=4){
      if(ordinary.rgba[i]>40&&impact.rgba[i]<0.85*ordinary.rgba[i])impactPixels++;
    }
    result.lens.impact={pixels:impactPixels,tick:impact.frame.tick,alpha:impact.frame.alpha};
    assert(ordinary.frame.tick===impact.frame.tick&&ordinary.frame.alpha===impact.frame.alpha,'impact arms sampled different endpoints');
    assert(impactPixels>16&&impact.frame.lens_passes.cut===1&&impact.frame.lens_passes.composition===1,'the lake impact did not wet the lens');
    assert(lensFailures.length===0,lensFailures.join('; '));
  }else if(mode==='rain-ground'||fullRain){
    await until(async()=>{
      const status=await evaluate(`game.frame(${now});game.report()`);
      return /^Cooked generation [0-9]+ drawn/.test(status);
    },'cooked wet ground drawn');
    await evaluate("game.edit_control('camera.island',2);game.edit_control('sun.elevation',35);game.edit_control('rain.time_scale',600)");
    const steps=async count=>{
      for(let i=0;i<count;i++){
        await until(()=>evaluate('game.frame_ready()'),'wet ground frame slot');
        await drive(1000/60);
      }
    };
    const source=(await Promise.all(['bed_reaches.wgsl','canopy.wgsl','wet_ground.wgsl']
      .map(file=>fs.readFile('crates/thrum-water/src/'+file,'utf8')))).join('\n');
    // Read the production ground function against the texture bound for the captured render.
    const evaluator=await fs.readFile('scripts/wet_ground_browser.wgsl','utf8');
    const sample=()=>evaluate(`(async()=>{
      const d=__devices.at(-1);
      const field=(__island.filmBindings??__island.bindings).find(e=>e.binding===26);
      if(!field)throw Error('the water film has no shared wetness texture');
      const code=${JSON.stringify(source+evaluator)};
      const module=d.createShaderModule({code});
      const stage=GPUShaderStage.COMPUTE;
      const entries=[{binding:0,visibility:stage,buffer:{type:'storage'}},
         {binding:26,visibility:stage,texture:{sampleType:'unfilterable-float'}}];
      const layout=d.createBindGroupLayout({entries});
      const pipeline=await d.createComputePipelineAsync({layout:d.createPipelineLayout({bindGroupLayouts:[layout]}),
        compute:{module,entryPoint:'probe_wet_ground'}});
      const size=80;
      const buffer=d.createBuffer({size,usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC});
      const readback=d.createBuffer({size,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
      const bind=d.createBindGroup({layout,entries:[{binding:0,resource:{buffer}},field]});
      const encoder=d.createCommandEncoder(), pass=encoder.beginComputePass();
      pass.setPipeline(pipeline);pass.setBindGroup(0,bind);pass.dispatchWorkgroups(1);pass.end();
      encoder.copyBufferToBuffer(buffer,0,readback,0,size);d.queue.submit([encoder.finish()]);
      await readback.mapAsync(GPUMapMode.READ);
      const values=Array.from(new Float32Array(readback.getMappedRange()));
      readback.unmap();readback.destroy();buffer.destroy();
      return {joint:values.slice(0,4),face:values.slice(4,8),shelter:values.slice(8,12), shiftedJoint:values.slice(12,16), oldJoint:values.slice(16,20)};
    })()`);
    await steps(2);
    await capture('ground-dry',0);
    const dry=await sample();
    await evaluate("game.edit_control('rain.rate',10)");
    await steps(21);
    await capture('ground-wet',0);
    const wet=await sample();
    await evaluate("game.edit_control('rain.rate',0);game.edit_control('rain.drying',100)");
    await steps(55);
    await capture('ground-dried',0);
    const dried=await sample();
    assert(dry.joint[0]===0&&dry.joint[1]===0,'joint starts dry');
    assert(wet.joint[0]>0.05&&wet.joint[1]>0&&wet.joint[2]>wet.face[2],
      `wetness should darken exposed paving and reach its joints first: ${JSON.stringify(wet)}`);
    assert(wet.shiftedJoint[2]>wet.oldJoint[2],'film follows the translated authored joint');
    assert(wet.shelter[0]===0&&wet.shelter[1]===0,'sheltered point must stay dry');
    assert(dried.joint[0]<wet.joint[0]*0.1&&dried.joint[2]===0,'film and then pores dry');
    assert(new Set(result.frames.map(frame=>frame.sha256_rgba)).size===3,'submitted ground states must differ');
    const layout=await evaluate(`(()=>{
      const device=__devices.at(-1), stage=GPUShaderStage.FRAGMENT;
      const count=entries=>entries.filter(e=>e.texture&&(e.visibility&stage)).length;
      return {forward:count(__island.forwardEntries),surface:count(__island.surfaceEntries),
        film:count(__island.filmEntries),limit:device.limits.maxSampledTexturesPerShaderStage};
    })()`);
    assert(layout.forward>0&&layout.surface>0&&layout.film>0&&
      [layout.forward,layout.surface,layout.film].every(count=>count<=layout.limit),'portable layouts');
    result.ground={dry,wet,dried,layout};
    if(fullRain){
      const state=()=>evaluate('(game.report(),{yard:waterRainYard,rings:__rainPasses,mirrors:__mirrorFilters,tiles:__island.yardDraws.length})');
      await evaluate("game.edit_control('camera.island',8);game.edit_control('rain.drying',0);game.edit_control('rain.rate',100)");
      await until(async()=>{
        await steps(4);
        const {yard}=await state();
        return yard[0]>18.112 && yard[1]>18.112;
      },'puddles standing beneath the full rain renderer');
      await evaluate("game.edit_control('rain.rate',10);game.edit_control('rain.time_scale',1)");
      await steps(65);
      const during=await state();
      assert(during.yard.slice(5).length===2&&during.yard.slice(5).every(n=>n>0)&&during.rings>0,
        `both rain bands must submit drops: ${JSON.stringify(during)}`);
      assert(during.mirrors>0&&during.tiles>0,'mirror views and the hollows surface must submit');
      await capture('puddles-and-film',0);
      if(mode==='rain-controls'){
        const preset=await fs.readFile('examples/water/rain.params.json','utf8');
        const refusal=await evaluate(`game.apply_params(${JSON.stringify(preset)})`);
        assert(!refusal,`rain preset was refused: ${refusal}`);
        assert(await evaluate("game.edit_control('rain.enabled',false);true"),'rain toggle');
        await evaluate("game.edit_control('rain.drying',3)");
        await steps(18);
        const fading=await state();
        assert(fading.yard.slice(5).some(n=>n>0),'existing rings must outlive the rain toggle');
        await steps(54);
        const stopped=await state();
        assert(stopped.yard.slice(5).every(n=>n===0),'all old drops should expire');
        await steps(4);
        assert(stopped.rings===(await state()).rings,'stopped rain still dispatched');
        await evaluate("game.edit_control('rain.enabled',true);game.edit_control('rain.drying',0)");
        await steps(15);
        const resumed=await state();
        assert(resumed.yard.slice(5).some(n=>n>0)&&resumed.rings>stopped.rings,'rain did not resume');
        result.live_rain={during,fading,stopped,resumed};
        const light=[];
        for(const [name,hour] of [['dawn',6.5],['noon',12],['sunset',18],['night',0.5]]){
          await evaluate(`game.edit_control('sky.solar_time',${hour})`);
          await steps(2);
          const value=await evaluate("JSON.parse(game.controls_json()).controls.find(c=>c.key==='sky.solar_time').value");
          assert(Math.abs(value-hour)<0.001,`solar time edit was not applied: ${value}`);
          const frame=await capture(`yard-${name}`,0);
          light.push({name,hour,image:frame.file,sha256:frame.sha256_rgba});
        }
        assert(new Set(light.map(frame=>frame.sha256)).size===light.length,'solar time produced identical submitted images');
        result.solar_time=light;
      }else{
        result.live_rain={during};
      }
    }
  }else if(mode==='rain-footfall'){
    await until(async()=>{
      const status=await evaluate(`game.frame(${now});game.report()`);
      return /^Cooked generation [0-9]+ drawn/.test(status);
    },'cooked footfall yard drawn');
    const step=async()=>{
      await until(()=>evaluate('game.frame_ready()'),'footfall frame slot');
      await drive(1000/60);
      return evaluate('(game.report(),globalThis.waterRainYard)');
    };
    await evaluate("game.edit_control('camera.island',8);game.edit_control('rain.rate',100);game.edit_control('rain.time_scale',600);game.edit_control('sun.elevation',29)");
    const separate=await until(async()=>{
      const state=await step();
      return state[0]>state[1] && state[1]>18.016 ? state : null;
    },'both puddles wet with a dry sill');
    await evaluate("game.edit_control('rain.rate',0);game.edit_control('rain.time_scale',1)");
    for(let i=0;i<65;i++)await step();
    await capture('still-puddles',0);
    await evaluate("game.edit_control('rain.walk',1)");
    const samples=[];
    for(let i=0;i<23;i++){
      await step();
      const {tick}=frameInfo(await evaluate('game.frame_info()'));
      const {fine}=await evaluate(`__readWake(${tick},[],null,[147.0,66.39,148.44])`);
      samples.push({tick,...fine});
    }
    const first=samples.find(row=>row.source>0.0004);
    const crossing=samples.find(row=>first&&row.tick>first.tick+3&&row.front>Math.max(0.00025,4*first.front));
    assert(first&&crossing,`no footfall propagated in the source puddle: ${JSON.stringify(samples)}`);
    assert(samples.every(row=>row.beyond===0&&row.beyondPotential===0),'wave leaked across the dry sill');
    await capture('footfall-in-motion',0);
    assert(result.frames[0].sha256_rgba!==result.frames[1].sha256_rgba,'the submitted footfall frame did not change');
    result.footfall={separate,first,crossing,samples};
  }else if(mode==='rain-rings'){
    await until(async()=>{
      const status=await evaluate(`game.frame(${now});game.report()`);
      return /^Cooked generation [0-9]+ drawn/.test(status);
    },'cooked rain yard drawn');
    const state=()=>evaluate('(game.report(),{yard:globalThis.waterRainYard,passes:globalThis.__rainPasses})');
    const frames=async count=>{
      for(let i=0;i<count;i++){
        await until(()=>evaluate('game.frame_ready()'),'rain frame slot');
        await drive(1000/60);
      }
      return state();
    };
    await evaluate("game.edit_control('camera.island',4);game.edit_control('rain.rate',100);game.edit_control('rain.time_scale',600)");
    await until(async()=>{
      const {yard}=await frames(4);
      return yard?.[0]>18.112 && yard[1]>18.112;
    },'filled paving puddle');
    await evaluate("game.edit_control('rain.rate',50);game.edit_control('rain.time_scale',1)");
    const wet=await frames(12);
    assert(wet.yard.slice(5).every(count=>count>0)&&wet.passes>0,`both rain bands must submit real drops: ${JSON.stringify(wet)}`);
    assert(wet.yard[3]===null,'roof column stayed dry');
    result.rain_layout=await evaluate(`(()=>{
      const device=__devices.at(-1), limits=device.limits;
      const count=stage=>Object.fromEntries(['texture','sampler','buffer'].map(type=>
        [type,__island.surfaceEntries.filter(entry=>(entry.visibility&stage)&&entry[type]).length]));
      return {
        field:__island.fieldLayout, textures:__island.rainTextures,
        vertex:count(GPUShaderStage.VERTEX), fragment:count(GPUShaderStage.FRAGMENT),
        limits:{texture:limits.maxSampledTexturesPerShaderStage,sampler:limits.maxSamplersPerShaderStage},
      };
    })()`);
    const {field,textures}=result.rain_layout;
    assert(field.find(entry=>entry.binding===20)?.texture?.sampleType==='unfilterable-float',
      'canopy must be a read-only texture');
    assert(field.find(entry=>entry.binding===21)?.sampler,'rain samples the shared array with its own sampler');
    assert(textures.some(({label,size})=>label==='sea filtered fields'&&
      (size.depthOrArrayLayers??size[2])===19),'shared cascade array must include the four rain planes');
    assert(!textures.some(({label})=>label==='rain bands'),'no separate rain field texture');
    for(const stage of ['vertex','fragment'])for(const type of ['texture','sampler'])
      assert(result.rain_layout[stage][type]<=result.rain_layout.limits[type],`${stage} ${type} limit`);
    await capture('rings-yard',0);
    await evaluate("game.edit_control('camera.island',6)");
    await frames(4);
    await capture('rings-lake',0);
    await evaluate("game.edit_control('rain.rate',0)");
    const fading=await frames(24);
    assert(fading.yard.slice(5).every(count=>count>0)&&fading.passes>wet.passes,'existing rings must run after the stop');
    const dry=await frames(44);
    assert(dry.yard[5]===0&&dry.yard[6]===0,'old rings must expire');
    const later=await frames(4);
    assert(dry.passes===later.passes,'dry rain passes must skip');
    await capture('still-lake',0);
    assert(result.frames[1].sha256_rgba!==result.frames[2].sha256_rgba,'lake appearance must change when the rings expire');
    result.rain={wet,fading,dry,later};
  } else if(mode==='rain-puddles'){
    await until(async()=>{
      const status=await evaluate(`game.frame(${now});game.report()`);
      return /^Cooked generation [0-9]+ drawn/.test(status);
    },'cooked rain yard drawn');
    const status=()=>evaluate('(game.report(),globalThis.waterRainYard)');
    assert((await evaluate('__island.yardDraws')).length===0,'the dry yard submitted puddle tiles');
    const step=async()=>{
      await until(()=>evaluate('game.frame_ready()'),'yard frame slot');
      await drive(1000/60);
      return status();
    };
    await evaluate("game.edit_control('camera.island',3);game.edit_control('rain.rate',100);game.edit_control('rain.time_scale',600)");
    const first=await until(async()=>{
      const state=await step();
      return state[0]!==null && state[1]!==null && state[0]!==state[1] ? state : null;
    },'separate paving puddles');
    await capture('rain-separate',0);
    const joined=await until(async()=>{
      const state=await step();
      return state[0]!==null && state[0]===state[1] && state[2]!==null &&
        Math.abs(state[2]-state[4])<0.0001 ? state : null;
    },'joined paving puddles and afloat float');
    await capture('rain-joined',200);
    await evaluate("game.edit_control('rain.rate',0)");
    const agrees=state=>state[2]!==null && Math.abs(state[2]-state[4])<0.0001;
    const high=await until(async()=>{
      const state=await step();
      return agrees(state)&&Math.abs(state[2]-state[0])<0.0001 ? state : null;
    },'float settles at the joined waterline');
    await evaluate("game.edit_control('rain.drying',100)");
    await until(async()=>{
      const state=await step();
      return state[0]!==null && state[1]!==null && state[0]!==state[1] &&
        agrees(state) && state[4]<high[4] ? state : null;
    },'puddles part while drying');
    await evaluate("game.edit_control('rain.drying',0)");
    const parted=await until(async()=>{
      const state=await step();
      return agrees(state)&&Math.abs(state[2]-state[0])<0.0001 ? state : null;
    },'float settles at the parted waterline');
    await capture('rain-parted',0);
    const submitted=await evaluate('__island.yardDraws');
    const draws=submitted.length;
    assert(draws>=3&&new Set(submitted).size>1&&submitted.every(count=>count>0),
      'the selected WebGPU surface must submit changing partial yard draws');
    assert(first[4]<joined[4]&&high[4]>parted[4]&&[first,joined,high,parted].every(s=>s[3]===null),
      'the float must rise and fall, with dry ground under the roof');
    assert(new Set(result.frames.map(frame=>frame.sha256_rgba)).size===3,'the submitted yard states must differ');
    result.rain={first,joined,high,parted,draws,submitted};
  } else if(mode==='fall'){
    await until(async()=>{
      const status=await evaluate(`game.frame(${now});game.report()`);
      return /^Cooked generation [0-9]+ drawn/.test(status);
    },'cooked fall island drawn');
    await evaluate("game.edit_control('spring.stage',1);game.edit_control('sun.elevation',65)");
    for(let step=0;step<40;step++){
      await until(()=>evaluate('game.frame_ready()'),'fall frame slot');
      await drive(1000/60);
    }
    await evaluate('__watchFall()');
    await capture('waterfall');
    const rows=await evaluate(`__fallInputs(${width},${height})`);
    const foam=await evaluate('__readFoam()');
    await capture('waterfall-next',1000/60);
    assert(result.frames[1].tick>result.frames[0].tick,'submitted fall clock must advance');
    assert(result.frames[0].sha256_rgba!==result.frames[1].sha256_rgba,'submitted fall must advance');
    assert(await evaluate('__fallDraws')>0,'waterfall draw must be submitted');
    assert(rows.length>12,'submitted white sheet must move across many rows: '+JSON.stringify(rows));
    const count=Math.max(3,Math.floor(rows.length/4));
    const average=group=>group.reduce((n,row)=>n+row.motion,0)/group.length;
    const lip=average(rows.slice(0,count)), foot=average(rows.slice(-count));
    assert(foot>1.12*lip,`foot ${foot} must move faster than lip ${lip}: ${JSON.stringify(rows)}`);
    assert(rows.every(row=>row.minDepth>0&&row.maxDepth<=1),'sheet motion needs corresponding depth');
    assert(foam.peak>0.03&&foam.filmCells>5,'submitted pool must hold foam');
    result.fall={rows,lip,foot,foam,draws:await evaluate('__fallDraws')};
  } else if(mode==='river-all'){
    await until(async()=>{
      const status=await evaluate(`game.frame(${now});game.report()`);
      return /^Cooked generation [0-9]+ drawn/.test(status);
    },'cooked river-all island drawn');
    const files=await evaluate('globalThis.waterRiverFiles');
    assert(files?.length===2&&files.every(([,key])=>/^[0-9a-f]{64}$/.test(key)),
      'both keyed river files must be loaded from the package');
    for(const [name,key] of files){
      const bytes=await fs.readFile(path.join(output,'rivers',key+'.river'));
      assert(bytes.subarray(12,44).toString('hex')===key,`stale packaged river ${name}`);
    }
    const controls=await evaluate('JSON.parse(game.controls_json()).controls');
    const keys=controls.map(control=>control.key);
    for(const key of ['river.enabled','river.flow_bands','spring.stage','lake.stage','sky.solar_time','sun.elevation','sun.azimuth','camera.river']){
      assert(keys.includes(key),`river-all missing typed control ${key}`);
    }
    const applyParams=async(text)=>{
      await evaluate(`(()=>{const refusal=game.apply_params(${JSON.stringify(text)});if(refusal)throw Error(refusal)})()`);
    };
    const paramsText=await fs.readFile(path.join(process.cwd(),'examples/water/river.params.json'),'utf8');
    await applyParams(paramsText);
    const flowPasses=await evaluate(`(()=>{
      const passes={flow:0,foam:0};
      const start=GPUCommandEncoder.prototype.beginComputePass;
      GPUCommandEncoder.prototype.beginComputePass=function(desc) {
        if(desc?.label?.includes('river flow bands'))passes.flow++;
        if(desc?.label?.endsWith('whitewater'))passes.foam++;
        return start.call(this,desc);
      };
      globalThis.__riverPasses=passes;
      return passes;
    })()`);
    for(const [camera,name] of [[17,'riffle'],[0,'pool'],[3,'ledge']]){
      await evaluate(`game.edit_control('camera.river',${camera})`);
      for(let tick=0;tick<(name==='ledge'?72:16);tick++){
        await until(()=>evaluate('game.frame_ready()'),'river-all frame slot');
        await drive(1000/30);
      }
      await capture(name);
    }
    const submitted=await evaluate('__riverPasses');
    const specialized=await evaluate('__island.source.includes("fn surface_flow(") && __island.source.includes("fn foam_surface(")');
    assert(specialized&&submitted.flow>flowPasses.flow&&submitted.foam>flowPasses.foam,'river-all flow bands and whitewater must submit');
    const [riffle,pool,ledge]=result.frames.map(frame=>frame.water);
    assert(riffle[0].edge_rms>3*pool[0].edge_rms && riffle[0].edge_rms>4,'riffle must glitter while the pool stays smooth');
    assert(ledge[0].bright_cover>0.001 && ledge[0].bright_cover>2*ledge[1].bright_cover,'bright foam cover must thin below the ledge');
    // Exercise live typed controls in Chrome: flow, lake stage, flow bands toggle, river selection toggle, solar time.
    await applyParams(JSON.stringify({'spring.stage':0.85,'lake.stage':0.85,'river.flow_bands':false}));
    for(let tick=0;tick<6;tick++){await until(()=>evaluate('game.frame_ready()'),'river-all control edit');await drive(1000/30);}
    await applyParams(JSON.stringify({'river.flow_bands':true,'river.enabled':true,'sun.elevation':48,'sun.azimuth':165}));
    // Chrome WebGPU realtime TAAU sequences: still riffle, still narrows foam, 2m stream pan,
    // 5m river bank walk, camera cut, and river.enabled toggle preserving Lake & Sea.
    await evaluate(`game.edit_control('camera.river',17)`);
    for(let tick=0;tick<6;tick++){await until(()=>evaluate('game.frame_ready()'),'river-all riffle settle');await drive(1000/30);}
    for(let step=0;step<4;step++){await until(()=>evaluate('game.frame_ready()'),'river-all riffle still');await drive(1000/30);await capture(`riffle_still_0${step}`);}
    await evaluate(`game.edit_control('camera.river',4)`);
    for(let tick=0;tick<16;tick++){await until(()=>evaluate('game.frame_ready()'),'river-all narrows settle');await drive(1000/30);}
    for(let step=0;step<4;step++){await until(()=>evaluate('game.frame_ready()'),'river-all narrows still');await drive(1000/30);await capture(`narrows_still_0${step}`);}
    await evaluate(`game.edit_control('camera.river_pan',0.01)`);
    for(let tick=0;tick<6;tick++){await until(()=>evaluate('game.frame_ready()'),'river-all pan warm');await drive(1000/30);}
    for(let step=0;step<6;step++){
      await evaluate(`game.edit_control('camera.river_pan',${(0.01+step*0.198).toFixed(3)})`);
      await until(()=>evaluate('game.frame_ready()'),'river-all stream pan');
      await drive(1000/30);
      await capture(`stream_pan_0${step}`);
    }
    await evaluate(`game.edit_control('camera.river_pan',0)`);
    await evaluate(`game.edit_control('camera.river',4)`);
    for(let tick=0;tick<4;tick++){await until(()=>evaluate('game.frame_ready()'),'river-all cut before');await drive(1000/30);}
    await capture('cut_before');
    await evaluate(`game.edit_control('camera.river',11)`);
    for(let step=0;step<2;step++){await until(()=>evaluate('game.frame_ready()'),'river-all cut after');await drive(1000/30);await capture(`cut_after_${step}`);}
    await evaluate(`game.edit_control('camera.river_walk',0.01)`);
    for(let tick=0;tick<8;tick++){await until(()=>evaluate('game.frame_ready()'),'river-all walk warm');await drive(1000/30);}
    for(let step=0;step<6;step++){
      await evaluate(`game.edit_control('camera.river_walk',${(0.01+step*0.198).toFixed(3)})`);
      await until(()=>evaluate('game.frame_ready()'),'river-all river walk');
      await drive(1000/30);
      await capture(`river_walk_0${step}`);
    }
    await evaluate(`game.edit_control('camera.river_walk',0)`);
    // Toggle river.enabled off at river mouth (12) and overlook (8) to verify Lake & Sea stay intact.
    await evaluate(`game.edit_control('camera.river',12)`);
    for(let tick=0;tick<4;tick++){await until(()=>evaluate('game.frame_ready()'),'river-all mouth on');await drive(1000/30);}
    await capture('mouth-on');
    await applyParams(JSON.stringify({'river.enabled':false}));
    for(let tick=0;tick<4;tick++){await until(()=>evaluate('game.frame_ready()'),'river-all mouth off');await drive(1000/30);}
    await capture('mouth-rivers-off');
    await evaluate(`game.edit_control('camera.river',8)`);
    for(let tick=0;tick<4;tick++){await until(()=>evaluate('game.frame_ready()'),'river-all overlook off');await drive(1000/30);}
    await capture('overlook-rivers-off');
    await applyParams(JSON.stringify({'river.enabled':true,'camera.river':2,'sun.elevation':6,'sun.azimuth':195}));
    for(let tick=0;tick<12;tick++){await until(()=>evaluate('game.frame_ready()'),'river-all sunset');await drive(1000/30);}
    await capture('rivers-sunset');
    assert(result.frames.length>=25&&new Set(result.frames.map(frame=>frame.sha256_rgba)).size===result.frames.length,'all river-all stills and realtime motion frames must submit distinct output');
    result.river_all={files,solves_in_page:0,controls:keys,passes:submitted};
  } else if(mode==='river-calm'){
    await until(async()=>{
      const status=await evaluate(`game.frame(${now});game.report()`);
      return /^Cooked generation [0-9]+ drawn/.test(status);
    },'cooked calm river island drawn');
    const flowPasses=await evaluate(`(()=>{
      const passes={flow:0,foam:0};
      const start=GPUCommandEncoder.prototype.beginComputePass;
      GPUCommandEncoder.prototype.beginComputePass=function(desc) {
        if(desc?.label?.includes('river flow bands'))passes.flow++;
        if(desc?.label?.endsWith('whitewater'))passes.foam++;
        return start.call(this,desc);
      };
      globalThis.__riverPasses=passes;
      return passes;
    })()`);
    for(const [camera,name] of [[17,'riffle'],[0,'pool'],[3,'ledge']]){
      await evaluate(`game.edit_control('camera.river',${camera})`);
      for(let tick=0;tick<(name==='ledge'?72:16);tick++){
        await until(()=>evaluate('game.frame_ready()'),'calm river frame slot');
        await drive(1000/30);
      }
      await capture(name);
    }
    const submitted=await evaluate('__riverPasses');
    const specialized=await evaluate('__island.source.includes("fn surface_flow(") && __island.source.includes("fn foam_surface(")');
    assert(specialized&&submitted.flow>flowPasses.flow&&submitted.foam>flowPasses.foam,'calm river flow and whitewater must submit');
    assert(result.frames.length===3&&new Set(result.frames.map(frame=>frame.sha256_rgba)).size===3,'three calm river cameras must submit distinct output');
    const [riffle,pool,ledge]=result.frames.map(frame=>frame.water);
    assert(riffle[0].edge_rms>3*pool[0].edge_rms && riffle[0].edge_rms>4,'riffle must glitter while the pool stays smooth');
    assert(ledge[0].bright_cover>0.001 && ledge[0].bright_cover>2*ledge[1].bright_cover,'bright foam cover must thin below the ledge');
    result.river_calm={passes:submitted};
  } else if(mode==='river'){
    const floats=()=>evaluate('(game.report(),globalThis.waterRiverFloats)');
    await until(async()=>{
      const status=await evaluate(`game.frame(${now});game.report()`);
      return /^Cooked generation [0-9]+ drawn/.test(status);
    },'cooked river island drawn');
    const files=await evaluate('globalThis.waterRiverFiles');
    assert(files?.length===2&&files.every(([,key])=>/^[0-9a-f]{64}$/.test(key)),
      'both keyed river files must be loaded from the package');
    for(const [name,key] of files){
      const bytes=await fs.readFile(path.join(output,'rivers',key+'.river'));
      assert(bytes.subarray(12,44).toString('hex')===key,`stale packaged river ${name}`);
    }
    const start=await floats();
    const riverDraws=async(name,delta)=>{
      const before=await evaluate('__island.draws.length');
      await capture(name,delta);
      const draws=await evaluate(`__island.draws.slice(${before})`);
      assert(draws.some(([,count])=>count>0),`${name} submitted no water draws`);
      return draws;
    };
    const streamDraws=await riverDraws('spring-stream',1000);
    await evaluate("game.edit_control('camera.river',11)");
    const outletDraws=await riverDraws('lake-river',1000/30);
    const course=[];
    for(const seconds of [15,30,50,70,95,125,160,200,250,300]){
      await until(()=>evaluate('game.frame_ready()'),'river float travel frame slot');
      await drive(seconds*1000-now);
      const positions=await floats();
      course.push({seconds,positions});
      if(positions[0][3]===1&&positions[0][4]>0)break;
    }
    const end=course.at(-1).positions;
    assert(start[0][3]>=3&&end[0][3]===1&&end[0][4]>0&&end[0].every(Number.isFinite),
      'the stream float did not enter the lake: '+JSON.stringify({start,course,end}));
    assert(new Set(result.frames.map(frame=>frame.sha256_rgba)).size===2,'both views must submit distinct frames');
    result.rivers={files,solves_in_page:0,streamDraws,outletDraws,start,course,end};
  } else if(mode==='channel'){
    const float=()=>evaluate('(game.report(),globalThis.waterChannelFloat)');
    await until(async()=>{
      const status=await evaluate(`game.frame(${now});game.report()`);
      return /^Cooked generation [0-9]+ drawn/.test(status);
    },'cooked channel drawn');
    const start=await float();
    await capture('channel-narrows',1000);
    const ripples=await inspectChannelRipples(evaluate);
    for(let i=0;i<12;i++){
      await until(()=>evaluate('game.frame_ready()'),'channel frame slot');
      await drive(1000/30);
    }
    // A repeat submission rewrites the settings with a zero step duration.
    // Read the transport made by a submitted tick using that tick's settings.
    const detail=await until(async()=>{
      await until(()=>evaluate('game.frame_ready()'),'channel transport frame slot');
      await drive(1000/30);
      const sample=await evaluate('__readFoam([[256,5],[228,5]])');
      return sample.parcels.length ? sample : null;
    },'submitted channel foam step',30000);
    const [fast,slow]=detail.parcels;
    assert(fast.speed[0]>1.3&&slow.speed[0]>0.4&&fast.speed[0]>slow.speed[0]+0.65,'foam detail did not move with the current: '+JSON.stringify(detail));
    assert(detail.filmCells>0,'no submitted foam film');
    const course=[];
    for(const seconds of [20,40,75,110,145,180,215,250,285,320,355,390]){
      await until(()=>evaluate('game.frame_ready()'),'float travel frame slot');
      await drive(seconds*1000-now);
      const position=await float();
      course.push({seconds,position});
      if(position[0]>350.5&&position[3]===0&&position[4]>0)break;
    }
    await evaluate("game.edit_control('camera.channel',3)");
    await capture('channel-mouth',1000/30);
    const end=await float();
    assert(start[0]<215&&start[3]===3&&end[0]>350.5&&end[3]===0&&end[4]>0&&end.every(Number.isFinite),'the float did not enter the sea: '+JSON.stringify({start,course,end}));
    result.channel={start,ripples,detail,course,end};
  } else if(mode==='foam'){
    const runFoam=async steps=>{
      for(let index=0;index<steps;index++){
        await until(()=>evaluate('game.frame_ready()'),'whitewater submission slot');
        await drive(1000/10);
      }
      await until(()=>evaluate('game.frame_ready()'),'whitewater endpoint ready');
      return {...await evaluate('__readFoam()'),time_ms:now,...frameInfo(await evaluate('game.frame_info()'))};
    };
    const running=await runFoam(46);
    await evaluate('game.apply_params(\'{"craft.present":0}\')');
    const after=await runFoam(9);
    const faded=await runFoam(260);
    assert(running.peak>0.12&&after.peak>0.08,'no retained film after removing the craft');
    assert(faded.peak<after.peak*0.55&&faded.mean<after.mean,'retained film did not fade');
    await capture('foam-trail-after-removal',0);
    result.trail={running,after,faded};
    const winds={};
    for(const wind of ['calm','trade','gale']){
      await cdp.call('Page.navigate',{url:url+`?foam=${wind}&speed=0&view=waterline&wake-bodies=1`},sid);
      await until(()=>evaluate('!!window.game'),'whitecaps scene');
      now=0;
      await evaluate('game.apply_params(\'{"craft.present":0}\')');
      winds[wind]=await runFoam(70);
      await capture('foam-'+wind,0);
    }
    assert(winds.calm.mean===0&&winds.trade.mean>0&&winds.gale.mean>winds.trade.mean,JSON.stringify(winds));
    result.whitecaps=winds;
  } else if(mode==='wake'){
    const status=()=>evaluate('(game.report(),globalThis.waterBodyStatus)');
    const head=await status(),samples=[],buoy=[];
    assert(head?.poses.length===9,'wake scene did not publish its fleet');
    let continuing=null;
    for(let index=0;index<670;index++){
      if(index===390)await evaluate(`game.apply_params('{"craft.speed":0}')`);
      await until(()=>evaluate('game.frame_ready()'),'free wake frame slot');
      await drive(1000/60);
      const wake=await status();
      if(!wake?.wakeTick)continue;
      buoy.push([wake.wakeTick,wake.poses[1][1]-head.poses[1][1],wake.poses[0][0]]);
      if(wake.wakeSample){
        const sample=await evaluate('__checkWakeSample('+JSON.stringify(wake.wakeSample)+')');
        if(sample&&!samples.some(entry=>entry.tick===sample.tick))samples.push(sample);
      }
      if(index===490){
        const [x,,z]=wake.poses[0];
        const coastSpeed=60*Math.abs(x-buoy.at(-2)[2]);
        continuing={...await evaluate('__readWake('+wake.wakeTick+',[],'+JSON.stringify([x,z])+')'),coastSpeed};
      }else if(index>=170&&index%18===0){
        await evaluate('__readWake('+wake.wakeTick+')');
      }
    }
    assert(Math.max(...buoy.map(item=>item[1]))>0.001&&Math.min(...buoy.map(item=>item[1]))< -0.001,
      'the float did not rise and fall on the calm sea');
    assert(continuing?.coastSpeed<0.05&&continuing.outsideHull>0.005,'no retained wake away from the stopped craft');
    assert(samples.length>1&&samples.some(sample=>Math.abs(sample.expected)>0.001),'no resolved public wake samples');
    assert(samples.every(sample=>Math.abs(sample.height-sample.expected)<0.00002),'public query differs from submitted wake');
    await capture('wake-sea',0);
    result.wake_sea={public_query:samples,buoy,after_stop:continuing};

    await cdp.call('Page.navigate',{url:url+'?wake=calm&location=lake&stone=1&view=shore&wake-bodies=0'},sid);
    await until(()=>evaluate('!!window.game'),'lake wake scene');
    now=0;
    const rings=[];
    for(let index=0;index<260;index++){
      await until(()=>evaluate('game.frame_ready()'),'free ring frame slot');
      await drive(index===0?0:1000/60);
      const wake=await status();
      if(index%12===0&&wake?.wakeTick)
        rings.push(await evaluate('__readWake('+wake.wakeTick+',[[184,28],[184,31],[184,40],[104,93]])'));
    }
    assert(rings.some(r=>r.tick<60&&r.peak.every(value=>value===0)),'the lake was disturbed before the impact');
    assert(rings.some(r=>r.tick>60&&r.peak[0]>0.002),'the impact did not raise rings');
    const initialRing=rings.find(r=>r.tick>60);
    const lateRing=rings.at(-1);
    assert(lateRing.radius>initialRing.radius+1.5,'the rings did not spread across the lake');
    assert(lateRing.peak[0]<Math.max(...rings.map(r=>r.peak[0]))*0.25,'the ring field did not die away');
    assert(rings.every(r=>r.heights[2]===0),'the shore carried a wave on dry ground');
    assert(rings.every(r=>r.heights[3]===0),'the pond received the lake rings');
    await capture('wake-lake',0);
    result.wake_lake=rings;
  }else if(mode==='bodies'){
    const bodyStatus=()=>evaluate('(game.report(),globalThis.waterBodyStatus)');
    const start=await bodyStatus();
    assert(start?.poses.length===9,'expected craft and eight floats');
    const ages=new Map();
    const replyKey=([body,posted,used])=>`${body}/${posted}/${used}`;
    const beforeStart=new Set(start.replies.map(replyKey));
    const collect=({replies})=>{
      for(const reply of replies) {
        const key=replyKey(reply);
        if(!beforeStart.has(key)){
          const [body,posted,used]=reply;
          ages.set(key,{body,posted,used,age:used-posted});
        }
      }
    };
    const reconcile=(from,to,records)=>{
      const counts=[0,0,0];
      for(const {age} of records){
        assert(age>=1&&age<=3,`invalid reply age ${age}`);
        counts[Math.min(age,3)-1]++;
      }
      for(const [index,key] of ['ageOne','ageTwo','ageOlder'].entries())
        assert(counts[index]===to[key]-from[key],`missing ${key} records: ${counts[index]} vs ${to[key]-from[key]}`);
    };
    for(let index=0;index<96;index++){
      await until(()=>evaluate('game.frame_ready()'),'free body frame slot');
      await drive(1000/120);
      collect(await bodyStatus());
    }
    await capture('bodies',0);
    const end=await bodyStatus();
    collect(end);
    assert(end.dispatches>25&&end.ageOne+end.ageTwo>90,'body replies did not reach the game');
    assert(end.blockingReads===0&&end.refused===0,'query counters indicate a block or capacity refusal');
    assert(end.poses.every(p=>p.length===7&&p.every(Number.isFinite)&&Math.abs(p[1])<4),'a body left the water');
    assert(Math.abs(end.poses[0][0]-start.poses[0][0])>0.8,'the craft did not move under thrust');
    assert(end.poses.slice(1).some((p,i)=>Math.abs(p[1]-start.poses[i+1][1])>0.05),'floats did not respond to the swell');
    reconcile(start,end,ages.values());
    const beforeHitch=new Set(ages.keys());
    await until(()=>evaluate('game.frame_ready()'),'frame slot before hitch');
    await drive(100);
    const hitch=await bodyStatus();
    collect(hitch);
    const hitchAges=[...ages].filter(([key])=>!beforeHitch.has(key)).map(([,record])=>record);
    assert(hitchAges.length>0,'hitch did not exercise a delivered reply');
    reconcile(end,hitch,hitchAges);
    assert(hitch.unavailable>end.unavailable&&hitch.blockingReads===0,'hitch did not account for the unavailable replies');
    for(const status of [start,end,hitch]) delete status.replies;
    result.bodies={start,ages:[...ages.values()].slice(0,beforeHitch.size),end,hitch,hitchAges};
  } else if(mode==='surf'){
    const checkpoint=Math.max(surfClockOrigin+2000,now+250);
    const frame=await capture('surf-trade',checkpoint-now);
    assert(frame.tick>0,'surf field checkpoint did not advance');
    await inspectSurf(evaluate,result,frame);
  } else if(mode==='island'){
    await capture('island',10000-now);
    await inspectIsland(evaluate,result);
  } else if(mode==='first-frame'||mode==='frames'){
    const rustc=execFileSync('rustup',['which','--toolchain',CHANNEL,'rustc'],{encoding:'utf8'}).trim();
    execFileSync('rustup',['run',CHANNEL,'cargo','build','--release','--locked','--offline','-p','water-scene','--example','field_oracle'],{stdio:'inherit',env:{...process.env,PATH:path.dirname(rustc)+path.delimiter+process.env.PATH,RUSTC_WRAPPER:''}});
    await capture('first',0,true);
    if(mode==='frames'){
      await capture('between',1000/240,true);await capture('repeat',0,true);const beforeHide=await capture('next',1000/120,true);
      // Real tab visibility events enter the normal page listener. Only their wall-clock
      // input is controlled, keeping this scripted trace in the same origin as frame().
      await evaluate(`globalThis.__clock=${now};Object.defineProperty(performance,'now',{configurable:true,value:()=>__clock})`);
      const other=await cdp.call('Target.createTarget',{url:'about:blank'});
      await cdp.call('Target.activateTarget',{targetId:other.targetId});
      await until(()=>evaluate('document.hidden'),'tab hidden');
      await drive(5000);await evaluate(`__clock=${now}`);
      await cdp.call('Target.activateTarget',{targetId});
      await until(()=>evaluate('!document.hidden'),'tab shown');
      result.visibility='Real tab switch and visibilitychange listener; scripted performance.now at the two events';
      await cdp.call('Target.closeTarget',{targetId:other.targetId});
      await evaluate('delete performance.now');
      // C02 oracle: discard the old partial tick, then hold the committed endpoint
      // for a fresh full interval. These expectations do not use submitted alpha.
      const heldTime=beforeHide.tick/60;
      for(const [name,delta]of [['shown',1000/240],['shown-repeat',0],['shown-held',1000/120]]){
        const frame=await capture(name,delta,true);
        frame.expected_clock={tick:beforeHide.tick,alpha:1,display_time:heldTime};
        assert(frame.tick===beforeHide.tick&&frame.alpha===1,`${name}: resume must hold the committed endpoint`);
        assert(Math.abs(frame.fields.time-heldTime)<1e-9,`${name}: held display time differs`);
      }
      const committed=await capture('shown-commit',1000/120,true);
      committed.expected_clock={tick:beforeHide.tick+1,alpha:0.25,display_time:(beforeHide.tick+0.25)/60};
      assert(committed.tick===beforeHide.tick+1&&Math.abs(committed.alpha-0.25)<1e-5,'resume did not start a fresh full tick interval');
      assert(Math.abs(committed.fields.time-committed.expected_clock.display_time)<1e-7,'resumed display time differs from independent lifecycle oracle');
      await capture('hitch',1500,true);
      await evaluate('__devices.at(-1).destroy()');await delay(100);await drive(5);
      await evaluate('game.recover_graphics()');
      await until(async()=>{await drive(5);await delay(100);return /recovered=1/.test(await evaluate('game.frame_info()'));},'recovered device');
      for(let i=0;i<8;i++){await until(()=>evaluate('game.frame_ready()'),'replacement frame slot');await drive(1000/120);await delay(30);}
      await capture('recovered',1000/240,true);result.recovery=await evaluate('game.frame_info()');
      assert(result.frames[1].tick===result.frames[2].tick&&result.frames[1].alpha===result.frames[2].alpha,'repeat changed the model clock');

      // Fill this generation's 600 completion samples with normal, uncaptured draws.
      const before=frameInfo(result.recovery);
      const history=await evaluate(`(async()=>{
        let time=${now};
        const presented=()=>Number(/presented=(\\d+)/.exec(game.frame_info())[1]);
        const goal=presented()+605;
        const deadline=performance.now()+90000;
        while(presented()<goal){
          if(performance.now()>deadline)throw Error('completion history saturation timed out');
          if(game.frame_ready())game.frame(time+=1000/60);
          await new Promise(resolve=>setTimeout(resolve,0));
        }
        return {time,info:game.frame_info()};
      })()`);
      now=history.time;
      const after=frameInfo(history.info);
      assert(after.presented-before.presented===605,'completion history did not fill');
      assert(after.generation===before.generation&&after.submission-before.submission>=605&&after.tick>before.tick,
        'frame report stayed stale when completion history filled');
      const saturated=await capture('history-full',1000/240,true);
      assert(saturated.submission===after.submission+1,'post-saturation capture was not the next submission');
      result.frame_report_history={before,after};
    }
  } else if(mode==='fixed' && (opticsRoute || diveRoute)){
    const routeParams=new URLSearchParams(route);
    if(!routeParams.has('bodies')){
      await until(async()=>{
        if(!await evaluate('game.frame_ready()'))return false;
        await drive(1000/60);
        const {status, faults}=await evaluate('({status:game.report(),faults:__faults})');
        assert(!faults.length,JSON.stringify(faults));
        if(/^(Asset load failed:|Graphics device unavailable:)/.test(status)) throw Error(status);
        return /^Cooked generation [0-9]+ drawn/.test(status);
      },'optics content drawn');
    }
    let checkpoints;
    const causticWindow=routeParams.has('dive')&&process.env.THRUM_WATER_ROUTE==='caustic-window';
    if(causticWindow){
      checkpoints=[[0,-50],[0.6,-50],[1.2,-50],[1.8,-50],[5.5,-12],[7,-12],[8.5,-12],[10,-12]]
        .map(([setback,pitch],index)=>['window-'+index,{
          'camera.depth':1.8,'camera.pitch':pitch,'camera.setback':setback,'camera.bearing':90,'sun.elevation':60,
        }]);
    }else if(routeParams.has('dive')&&process.env.THRUM_WATER_ROUTE==='under-light'){
      const site=routeParams.get('location')??'lake';
      const shallow=['swash','pond'].includes(site);
      const openSea=['sea','deep-sea'].includes(site);
      const views=shallow?[['through-shallows',-2,-73,90]]:[
        ['bed-0.5m',0.5,-45,90],['bed-3m',3,-45,90],['level-0.5m',0.5,0,90],['level-1m',1,0,90],['level-3m',3,0,90],
        ['shaft-1m',1,67,228],['away-1m',1,22,228],['sunk-float',0.5,-20,349],
        ['keel-side',0.82,49,200],
        ['shaft-3m',3,67,228],['away-3m',3,22,228],
        ...(openSea?[['shaft-10m',10,67,228],['away-10m',10,22,228],['level-10m',10,0,90]]:[]),
        ...(site==='deep-sea'?[['bed-20m',20,-35,90],['level-20m',20,0,90]]:[]),
      ];
      checkpoints=views.map(([name,depth,pitch,bearing])=>[name,{
        'camera.depth':depth,'camera.pitch':pitch,'camera.bearing':bearing,
        'camera.setback':name==='sunk-float'?5.7:name==='keel-side'?1.55:0,
        'camera.lateral':name==='keel-side'?-2.2:0,
        'camera.fov':/^(shaft|away)-/.test(name)?55:name==='sunk-float'?60:name==='keel-side'?85:105,'sun.elevation':60,
      }]);
    }else if(routeParams.has('dive')){
      checkpoints=[
        ['up-1m',{'camera.depth':1,'camera.pitch':89.99}],
        ['inclined-1m',{'camera.depth':1,'camera.pitch':45}],
        ['level-0.5m',{'camera.depth':0.5,'camera.pitch':0}],
        ['down-3m',{'camera.depth':3,'camera.pitch':-35}],
      ];
      if(routeParams.get('location')==='swash'){
        checkpoints=[
          ['above-swash',{'camera.depth':-0.35,'camera.pitch':0}],
          ['split-swash',{'camera.depth':0,'camera.pitch':0}],
          ['under-swash',{'camera.depth':0.25,'camera.pitch':25}],
        ];
      }else if(['sea','deep-sea','lake-high-stage'].includes(routeParams.get('location'))){
        checkpoints.push(
          ['up-5m',{'camera.depth':5,'camera.pitch':89.99}],
          ['inclined-5m',{'camera.depth':5,'camera.pitch':45}],
        );
        if(['sea','deep-sea'].includes(routeParams.get('location')))checkpoints.push(
          ['level-10m',{'camera.depth':10,'camera.pitch':0}],
          ['down-10m',{'camera.depth':10,'camera.pitch':-35}],
        );
        if(routeParams.get('location')==='deep-sea')checkpoints.push(
          ['level-20m',{'camera.depth':20,'camera.pitch':0}],
          ['down-20m',{'camera.depth':20,'camera.pitch':-35}],
        );
      }
    }else if(routeParams.has('island')){
      checkpoints=[['beach-noon',{'camera.island':0}],['lake-noon',{'camera.island':1}],
        ['pond-noon',{'camera.island':2}],['lake-high-noon',{'camera.island':7}],['lake-shore-noon',{'camera.island':11}],
        ['beach-down-noon',{'camera.island':8}],['lake-down-noon',{'camera.island':9}],
        ['pond-down-noon',{'camera.island':10}]];
    }else if(routeParams.has('bodies')){
      checkpoints=[['hull-2',{'camera.optics_height':2,'sun.elevation':60}],
        ['hull-6',{'camera.optics_height':6,'sun.elevation':60}]];
    }else{
      checkpoints=[['noon',60],['low-sun',6],['night',-18]].flatMap(([name,sun])=>
        [2,40].map(height=>[name+'-'+height,{'camera.height':height,'camera.bearing':90,'camera.pitch':sun===60?-33.024:-18.004,'sun.elevation':sun}]));
      checkpoints.push(['submerged-noon-6',{'camera.height':6,'camera.bearing':90,'camera.pitch':-33.024,'sun.elevation':60}]);
    }
    const checkpointFile=process.env.THRUM_WATER_FIXED_CHECKPOINTS;
    if(checkpointFile){
      const authored=JSON.parse(await fs.readFile(checkpointFile,'utf8'));
      checkpoints=authored.map(([name,parameters,seconds])=>[name,JSON.parse(parameters),seconds]);
      result.controls=await evaluate('JSON.parse(game.controls_json()).controls');
    }
    const stepSeconds = 0.016666667;
    const displaySeconds = frame => (frame.tick - 1 + frame.alpha) * stepSeconds;
    let clockOffset = 0;
    if(warmFixed){
      await until(()=>evaluate('game.frame_ready()'),'free fixed clock calibration slot');
      await drive(2000);
      const anchor = frameInfo(await evaluate('game.frame_info()'));
      clockOffset = now / 1000 - displaySeconds(anchor) - stepSeconds;
    }
    if(fixedLivePreset){
      const before=await evaluate('__forcingUploads.length');
      await evaluate(`game.edit_control('wind.preset',${JSON.stringify(fixedLivePreset)})`);
      await until(async()=>{
        if(await evaluate('game.frame_ready()'))await drive(1000/60);
        return await evaluate('__forcingUploads.length')>before;
      },`submitted live preset ${fixedLivePreset}`,5000);
      const publication=frameInfo(await evaluate('game.frame_info()'));
      const settledBy=displaySeconds(publication)+7;
      assert(checkpoints.every(([, , seconds])=>seconds>=settledBy),
        'fixed live views need seven seconds for the published response to settle');
      result.live_preset={name:fixedLivePreset,publication,settled_by: settledBy};
    }
    for(const [index,[name,params,seconds]] of checkpoints.entries()){
      const set = async values => {
        const refusal = await evaluate(`game.apply_params(${JSON.stringify(JSON.stringify(values))})`);
        assert(!refusal, `${name}: ${refusal}`);
      };
      if(surfaceRelative) await set({'camera.vertical_offset':0});
      await set(params);
      if(warmFixed){
        for(let step=24;step>=1;step--){
          const time=(seconds + clockOffset - step * stepSeconds)*1000;
          assert(time>=now,`${name}: warm-up precedes the browser clock`);
          await until(()=>evaluate('game.frame_ready()'),'free warm-up frame slot');
          await drive(time-now);
        }
      }
      const advance=seconds===undefined ? (causticWindow&&index>0?0:1000/60) : (seconds + clockOffset)*1000-now;
      assert(advance>=0,`${name}: checkpoint precedes the browser clock`);
      if(surfaceRelative && params['camera.height']===1){
        const pitch = await evaluate("JSON.parse(game.controls_json()).controls.find(c=>c.key==='camera.pitch').value");
        await set({'camera.pitch':-89.99,'camera.vertical_offset':8});
        await evaluate('__armWaterSurfaceEye()');
        await until(()=>evaluate('game.frame_ready()'),'free surface probe frame slot');
        await drive(advance);
        const probeFrame = frameInfo(await evaluate('game.frame_info()'));
        const probe = await evaluate('__readWaterSurfaceEye()');
        const top = surfaceTop(probe);
        await set({'camera.pitch':pitch,'camera.vertical_offset':top});
        const frame = await capture(name,0);
        const eye = await evaluate('__waterSurfaceEyeView()');
        assert(frame.tick===probeFrame.tick&&frame.alpha===probeFrame.alpha,`${name}: surface probe time differs`);
        assert(Math.abs(displaySeconds(frame) - (seconds - stepSeconds)) < stepSeconds,
          `${name}: calibrated presentation time differs from the fixed checkpoint`);
        assert(eye[0]===probe.view[32]&&eye[2]===probe.view[34],`${name}: eye moved horizontally`);
        assert(Math.abs(eye[1]-top-1)<0.001,`${name}: eye clearance differs`);
        frame.surface_relative={top_surface_m:top,eye_height_m:eye[1],clearance_m:eye[1]-top,
          probe_tick:probeFrame.tick,probe_alpha:probeFrame.alpha,probe_submission:probeFrame.submission,
          presentation_seconds:displaySeconds(probeFrame),warm_steps:24};
        frame.camera_controls={...params,'camera.vertical_offset':top};
      }else{
        const frame=await capture(name,advance);
        frame.camera_controls=params;
      }
    }
  } else if(mode==='fixed' && mirrorRoute){
    now=await evaluate('performance.now()');
    await until(async()=>{
      if(!await evaluate('game.frame_ready()'))return false;
      await drive(1000/60);
      const status=await evaluate('game.report()');
      if(status.startsWith('Asset load failed:'))throw Error(status);
      return /^Cooked generation [0-9]+ drawn/.test(status);
    },'cooked island fixed checkpoints');
    const cases=mirrorRoute.includes('trade')
      ? [['breeze',1,0,0.2],['trade',1,0,1],['sea-2m',13,0,1],['sea-40m',14,0,1]]
      : [['lake-2m',1,-27.8,0],['lake-10m',7,-26,0],['waterline',1,0,0],
         ['sea-2m',13,0,0],['sea-40m',14,0,0]];
    for(const [name,view,tilt,waves] of cases){
      const params={'camera.island':view,'camera.tilt':tilt,'sun.elevation':60,'lake.waves':waves};
      await evaluate(`game.apply_params(${JSON.stringify(JSON.stringify(params))})`);
      const frame=await capture(name,1000/60);
      frame.camera_controls=params;
    }
  } else if(mode==='fixed' && surfInspection){
    const views=['sand','beach','offshore','lee','headland','island','seaward','handoff','approach'];
    const swellStills=process.env.THRUM_WATER_SWELL_STILLS!==undefined;
    for(const [index,name] of views.entries()){
      if(swellStills && index!==2 && index!==7)continue;
      await evaluate(`game.edit_control('camera.island',${index})`);
      for(let phase=0;phase<3;phase++){
        const seconds=swellStills?16+index*2.7+phase*(6.5/3):16+0.9*(3*index+phase);
        const timestamp=surfClockOrigin+seconds*1000;
        assert(timestamp>=now,'surf fixed checkpoint precedes the clock anchor');
        const frame=await capture(`surf-${name}-${phase}`,timestamp-now);
        assert(Math.abs(frame.observation-seconds)<0.00005,`${name}: surf checkpoint drifted`);
      }
    }
  } else if(mode==='fixed'){
    for(const [name,height,bearing]of [['noon-2-along',2,90],['noon-2-across',2,0],['noon-40-along',40,90],['noon-40-across',40,0]]){
      await evaluate(`game.apply_params(${JSON.stringify(JSON.stringify({'camera.height':height,'camera.bearing':bearing,'sun.elevation':60}))})`);
      await capture(name,10000-now);
    }
  } else {
    // Page's own RAF timestamps drive the ordinary scene loop; each image is the frame it submitted.
    const view=Number(process.env.THRUM_WATER_ISLAND_CAMERA??'0');
    const offshore=surfInspection&&view===2;
    const routeParams=new URLSearchParams(route);
    const dive=routeParams.has('dive');
    const diveLocation=routeParams.get('location')??'lake';
    const diveDepth=['pond','swash'].includes(diveLocation)?0.35:0.6;
    const retreat=['lake','lake-high-stage'].includes(diveLocation)?-0.4:0.9;
    const diveHold=process.env.THRUM_WATER_DIVE_HOLD?.split(',').map(Number);
    const causticWindow=dive&&process.env.THRUM_WATER_ROUTE==='caustic-window';
    const diveBearing=Number(process.env.THRUM_WATER_DIVE_BEARING??90);
    const diveSetback=Number(process.env.THRUM_WATER_DIVE_SETBACK??0);
    const diveLateral=Number(process.env.THRUM_WATER_DIVE_LATERAL??0);
    const diveSun=Number(process.env.THRUM_WATER_DIVE_SUN??60);
    const diveFov=Number(process.env.THRUM_WATER_DIVE_FOV??105);
    const diveTravel=Number(process.env.THRUM_WATER_DIVE_TRAVEL??diveDepth);
    const diveView=dive?(diveHold??(causticWindow?[1.8,-12]:undefined)??new Map([
      ['dive-up-1m',[1,89.99]],['dive-inclined-1m',[1,45]],
      ['dive-up-5m',[5,89.99]],['dive-inclined-5m',[5,45]],['dive-hold',[0,0]],
    ]).get(process.env.THRUM_WATER_ROUTE)):undefined;
    const sweepDive=dive&&!diveView;
    const depthTour=dive&&Number.isFinite(Number(process.env.THRUM_WATER_DIVE_TRAVEL));
    const shoreWalk=routeParams.has('channel')&&process.env.THRUM_WATER_ROUTE==='shore-walk';
    const fleetPan=routeParams.has('foam')&&process.env.THRUM_WATER_ROUTE==='optics-pan';
    const seaVista=routeParams.has('optics')&&process.env.THRUM_WATER_ROUTE==='sea-vista';
    const galePanHitch=seaVista&&process.env.THRUM_WATER_GALE_PAN_HITCH!==undefined;
    const craftPass=routeParams.has('foam')&&process.env.THRUM_WATER_ROUTE==='craft-pass';
    const lensCrossing=dive&&process.env.THRUM_WATER_ROUTE==='lens-crossing';
    const waterMotion=shoreWalk||fleetPan||craftPass;
    const timedBeach=surfInspection&&view<=1;
    const timedUnderLight=dive&&process.env.THRUM_WATER_ROUTE==='under-light';
    const routeDuration=rainMotion ? 5500 : lensCrossing||shoreWalk||timedBeach||timedUnderLight ? 5000
      : seaVista ? 2200 : fleetPan||craftPass ? 4000 : 1800;
    const exportFrames=shore?1240:liveQuarterTurn?220:captureScale!==null&&routeDuration>1800?240:120;
    const duration=boat?16000:bank?32000:shore?(dock?16000:walk==='reef'?12000:18500):mirrorWind?11000:mirrorPan?6000:liveQuarterTurn?18000:quarterTurn?9000:cloudMotion?20500:offshore?22000:depthTour?20000:
      captureScale!==null?routeDuration:surfInspection?12000:dive?5000:waterMotion?4000:1000;
    const qualityChanges=(process.env.THRUM_WATER_QUALITY_CHANGES||'').split(',').filter(Boolean).map(pair=>{
      const [time,preset]=pair.split(':');
      assert(Number.isFinite(Number(time))&&['low','medium','high','ultra'].includes(preset),'invalid quality change');
      return {at:Number(time)*1000,preset};
    });
    const lensDryClearance=2.0;
    // Bound offered frames for a full 1440p take. Each accepted frame still
    // uses the page's current RAF time and is retained in submission order.
    const spacing=bank||boat?30:shore?15:rainMotion?55:mirrorMotion?mirrorWind?110:70:captureScale!==null?(routeDuration>1800?25:0):quarterTurn?90:cloudMotion?200:offshore?200:depthTour?290:surfInspection?100:dive?50:waterMotion?40:0;
    if(mirrorMotion){
      if(mirrorWind) assert(mirrorRoute.includes('calm'),'live mirror wind starts at calm');
      const refusal=await evaluate(`game.apply_params('{"camera.island":1,"sun.elevation":${process.env.THRUM_WATER_DAWN==='1'?2:60}}')`);
      assert(!refusal,refusal);
      now=await evaluate('performance.now()');
      await until(async()=>{
        if(!await evaluate('game.frame_ready()'))return false;
        await drive(1000/60);
        const status=await evaluate('game.report()');
        if(status.startsWith('Asset load failed:'))throw Error(status);
        return /^Cooked generation [0-9]+ drawn/.test(status);
      },'cooked island motion');
      now=await evaluate(`(()=>{const t=performance.now();game.set_paused(true,t);game.set_paused(false,t);return t})()`);
    }
    if(shore){
      const params=itinerary==='weather' ? JSON.parse(await fs.readFile(new URL('../examples/water/front-walk.params.json', import.meta.url),'utf8')) :
        ['cross','ride'].includes(itinerary) ? {'walk.across':true} :
        ['full','play'].includes(itinerary) ? {'river.depth':itinerary} : {};
      const refusal=await evaluate(`game.apply_params(${JSON.stringify(JSON.stringify(params))})`);
      assert(!refusal,refusal);
      for(let i=0;i<8;i++){
        await until(()=>evaluate('game.frame_ready()'),'stationary preroll slot');
        await drive(0);
      }
      await until(()=>evaluate('game.frame_ready()'),'stationary preroll completion');
      const status=await evaluate('game.report()');
      if(boat) assert(!status.startsWith('Asset load failed'),status);
      else assert(/^Cooked generation [0-9]+ drawn/.test(status),status);
      result.shore={scene:boat|| (bank?'slanted-shelter':walk||dock),itinerary,params,quality:shoreQuery.get('quality')};
      if(itinerary==='weather') result.weather={front_time:Number(shoreQuery.get('front-time')),weather_speed:Number(shoreQuery.get('weather-speed')),spatial_air:shoreQuery.get('front-air')==='spatial',params};
      if(dock)await evaluate('globalThis.__dockReadings=[]');
    }
    if(shoreWalk){
      const view=Number(process.env.THRUM_WATER_CHANNEL_CAMERA??6);
      await evaluate(`game.edit_control('camera.channel',${view})`);
      result.channel_camera=view;
    }
    if(fleetPan)await evaluate("game.apply_params('{\"camera.optics_height\":6,\"sun.elevation\":6}')");
    if(seaVista) await evaluate("game.apply_params('{\"camera.height\":40,\"camera.bearing\":75,\"camera.pitch\":-5,\"sun.elevation\":6}')");
    const captureSpacing=galeTurn&&!mirrorMotion&&!routeParams.has('rain')?90:spacing;
    if(galeTurn){
      const view=liveQuarterTurn ? '{"camera.height":10,"camera.bearing":90,"sun.elevation":60}'
        : '{"camera.height":6,"camera.bearing":90,"camera.pitch":-13,"sun.elevation":35}';
      const refusal=await evaluate(`game.apply_params(${JSON.stringify(view)})`);
      assert(!refusal,refusal);
      now=await evaluate(`(()=>{const t=performance.now();game.set_paused(true,t);game.set_paused(false,t);return t})()`);
      if(liveQuarterTurn){
        assert(routeParams.get('optics')==='trade','live gale turn starts in Trade');
        const before=await evaluate('__forcingUploads.length');
        await evaluate("game.edit_control('wind.preset','gale',performance.now())");
        let firstPublication;
        let submitted;
        await until(async()=>{
          submitted=await evaluate(`(()=>{
            const t=performance.now();
            if(game.frame_ready())game.frame(t);
            return {now:t,frame:game.frame_info(),forcing_uploads:__forcingUploads.length};
          })()`);
          if(submitted.forcing_uploads>before)firstPublication??=submitted;
          return firstPublication && submitted.now-firstPublication.now>=6500;
        },'settled live Gale before the wind turn',15000);
        now=submitted.now;
        result.live_gale={preset:'gale',publication:firstPublication,settled:submitted};
      }
    }
    if(dive){
      const [depth,pitch]=diveView??[lensCrossing?-lensDryClearance:-diveDepth,0];
      result.dive_camera=diveView?{depth,pitch,bearing:diveBearing,sun:diveSun}:
        {sweep_depth:diveDepth,maximum_depth:diveTravel,pitch,bearing:diveBearing,sun:diveSun};
      const surfaceFollow=depthTour||(process.env.THRUM_WATER_ROUTE==='under-light'&&diveView?.[0]===0);
      if(lensCrossing)Object.assign(result.dive_camera,{dry_clearance:lensDryClearance, maximum_depth:1.25, maximum_pitch:45});
      result.dive_camera.surface_follow=surfaceFollow;
      result.dive_camera.setback=diveSetback;
      result.dive_camera.lateral=diveLateral;
      if(causticWindow)result.dive_camera.maximum_setback=diveSetback+10;
      await evaluate(`game.edit_control('camera.surface_follow',${Number(surfaceFollow)});game.edit_control('camera.setback',${diveSetback+(surfaceFollow?1.7:0)});game.edit_control('camera.lateral',${diveLateral});game.edit_control('camera.pitch',${pitch});game.edit_control('camera.depth',${depth});
        game.edit_control('camera.bearing',${diveBearing});game.edit_control('camera.fov',${diveFov});game.edit_control('sun.elevation',${diveSun})`);
      await until(async()=>{
        if(!await evaluate('game.frame_ready()'))return false;
        const {status,faults}=await evaluate('game.frame(performance.now());({status:game.report(),faults:__faults})');
        assert(!faults.length,JSON.stringify(faults));
        if(/^(Asset load failed:|Graphics device unavailable:)/.test(status))throw Error(status);
        return /^Cooked generation [0-9]+ drawn/.test(status);
      },'cooked dive scene drawn');
      await until(()=>evaluate('game.frame_ready()'),'dive warm-up completion');
    }
    if(surfInspection){
      assert(Number.isInteger(view)&&view>=0&&view<=8,'invalid surf camera');
      if(handoffCut)assert(view===7,'start at the foam handoff camera');
      await evaluate(`game.edit_control('camera.island',${view})`);
      result.surf_camera=view;
      await until(async()=>{
        const status=await evaluate('game.frame(performance.now());game.report()');
        return /^Cooked generation [0-9]+ drawn/.test(status);
      },'cooked surf drawn');
      for(let frame=0;frame<8;frame++){
        await until(()=>evaluate('game.frame_ready()'),'free surf warm-up slot');
        await evaluate('game.frame(performance.now())');
      }
      await until(()=>evaluate('game.frame_ready()'),'surf warm-up completion');
    }
    if(cloudMotion){
      now=await evaluate('performance.now()');
      await until(async()=>{
        if(!await evaluate('game.frame_ready()'))return false;
        const status=await evaluate(`game.frame(${now});game.report()`);
        if(status.startsWith('Asset load failed:'))throw Error(status);
        return /^Cooked generation [0-9]+ drawn/.test(status);
      },'cooked cloud scene drawn');
    }
    if(rainMotion){
      assert(captureScale!==null,'the rain motion proof requires a TAAU render scale');
      now=await evaluate('performance.now()');
      await until(async()=>{
        if(!await evaluate('game.frame_ready()'))return false;
        return /^Cooked generation [0-9]+ drawn/.test(await evaluate(`game.frame(${now});game.report()`));
      },'prepared full rain yard');
      const view={walk:11,fill:4,pan:25,'film-pan':13,cut:20}[rainMotion];
      await evaluate(`game.edit_control('camera.island',${view});game.edit_control('sun.elevation',24);
        game.edit_control('rain.rate',10);game.edit_control('rain.time_scale',600)`);
      if(rainMotion==='pan')await evaluate("game.edit_control('sun.azimuth',146)");
      for(let i=0;i<(rainMotion==='fill'?84:150);i++){
        await until(()=>evaluate('game.frame_ready()'),'rain preparation frame slot');
        await drive(1000/60);
      }
      await evaluate(`game.edit_control('rain.time_scale',${rainMotion==='fill'?240:1})`);
      result.rain_motion=rainMotion;
    }
    if(captureScale!==null){
      assert(Number.isInteger(captureScale),'render scale must be a supported integer percent');
      await until(()=>evaluate('game.frame_ready()'),'free render scale slot');
      await evaluate(`game.set_capture_render_scale(${captureScale})`);
      now=await evaluate(`(()=>{const t=performance.now();game.set_paused(true,t);game.set_paused(false,t);return t})()`);
      result.requested_scale_percent=captureScale;
    }
    await evaluate(`globalThis.__motion=[];globalThis.__intervals=[];globalThis.__motionDone=false;globalThis.__start=null;globalThis.__cameraCut=null;globalThis.__windEdit=null;globalThis.__motionOmissions=null;
      globalThis.__profileChange=null;globalThis.__mirrorWindEdits=[];
      globalThis.__qualityEdits=[];
      const changes=${JSON.stringify(qualityChanges)};
      let lastOpportunity=-Infinity;
      globalThis.__opportunities=0;const presented=()=>Number(/presented=(\\d+)/.exec(game.frame_info())[1]);
      globalThis.__firstPresented=presented();globalThis.__expected=0;
      globalThis.__waterHistoryBySubmission={};
      const collect=()=>{let image;while((image=game.capture())){if(__motion.length>=${exportFrames})throw Error('motion export reached its ${exportFrames}-image allowance');__motion.push(image);}};
      const drain=()=>{
        collect();
        if(__motion.length===__expected){
          __motionOmissions=game.capture_omissions();
          game.end_capture();
          __motionDone=true;
          return;
        }
        setTimeout(drain,5);
      };
      const loop=timestamp=>{
        __start??=timestamp;const elapsed=timestamp-__start;
        __intervals.push(timestamp);collect();
        const change=changes[__qualityEdits.length];
        if(change&&elapsed>=change.at){
          game.edit_control('water.quality',change.preset,timestamp);
          __qualityEdits.push({...change,elapsed,before:presented()});
        }
        if(${sweepDive}){
          const down=Math.max(0,Math.min(elapsed,${duration}-elapsed));
          const depth=${depthTour}?(down<4000?${diveDepth}*Math.sin((down/2000-1)*Math.PI/2)**3:
            ${diveDepth}+${diveTravel-diveDepth}*0.5*(1-Math.cos(Math.PI*(down-4000)/6000))):
            ${-diveDepth}*Math.cos(2*Math.PI*elapsed/${duration});
          if(${depthTour}){
            const below=Math.max(0,depth-${diveDepth});
            const hullPitch=32*Math.min(1,below/4);
            const bed=Math.max(0,Math.min(1,(depth/${diveTravel}-0.8)/0.2));
            const bedView=bed*bed*(3-2*bed);
            game.edit_control('camera.pitch',hullPitch+(-35-hullPitch)*bedView);
            const release=Math.min(1,below/1.5);
            const follow=1-release*release*(3-2*release);
            game.edit_control('camera.surface_follow',follow);
            game.edit_control('camera.setback',(${diveSetback}*follow+1.7+${retreat}*below)*(1-bedView));
          }
          if(${lensCrossing}){
            const submerge=0.5-0.5*Math.cos(2*Math.PI*elapsed/${duration});
            game.edit_control('camera.depth',(${lensDryClearance}+1.25)*submerge-${lensDryClearance});
            game.edit_control('camera.pitch',45*submerge);
          }else game.edit_control('camera.depth',depth);
        }
        else if(${causticWindow})game.edit_control('camera.setback',${diveSetback}+5*(1-Math.cos(2*Math.PI*elapsed/${duration})));
        else if(${shoreWalk})game.edit_control('camera.channel_walk',Math.min(1,elapsed/${duration}));
        else if(${mirrorMotion}){
          const progress=Math.min(1,elapsed/${duration});
          if(${mirrorPan}){
            game.edit_control('camera.pan',-46+92*progress);
            game.edit_control('camera.tilt',-27.8*Math.sin(Math.PI*progress));
          }else{
            const preset=elapsed>=5000?'trade':elapsed>=1000?'breeze':'calm';
            if(__mirrorWindEdits.at(-1)?.preset!==preset){
              const refusal=game.apply_params(JSON.stringify({'wind.preset':preset}));
              if(refusal)throw Error(refusal);
              __mirrorWindEdits.push({preset,elapsed:elapsed/1000,uploads:__forcingUploads.length});
            }
          }
        }
        else if(${JSON.stringify(rainMotion)}){
          const route=${JSON.stringify(rainMotion)};
          if(route==='pan') game.edit_control('camera.pan',130*Math.min(1,elapsed/${duration})-66);
          if(route==='film-pan') game.edit_control('camera.pan',22*Math.min(1,elapsed/${duration})-11);
          if(route==='walk'&&elapsed>300&&!__profileChange){
            game.edit_control('rain.walk',1);
            __profileChange={driver_elapsed:elapsed/1000,next_capture_index:presented()-__firstPresented,enabled:'marker walk'};
          }
          if(route==='cut'&&elapsed>2100&&!__cameraCut){
            game.edit_control('camera.island',13);
            game.mark_capture_camera_cut();
            __cameraCut={from:20,to:13,driver_elapsed:elapsed/1000,next_capture_index:presented()-__firstPresented};
          }
        }
        else if(${fleetPan})game.edit_control('camera.optics_pan',48*Math.min(1,elapsed/${duration})-24);
        else if(${seaVista})game.edit_control('camera.bearing',75+30*Math.min(1,elapsed/${duration}));
        else if(!${shore}&&!${dive}&&!${surfInspection}&&!${cloudMotion}&&!${galeTurn}&&!${craftPass}&&!${historyTransitions})game.edit_control('camera.bearing',90+elapsed*0.012);
        if(${historyTransitions}&&elapsed>=300&&__cameraCut===null){
          game.edit_control('camera.bearing',155);
          game.mark_capture_camera_cut();
          __cameraCut={driver_elapsed:elapsed/1000,next_capture_index:presented()-__firstPresented};
        }
        if(${historyTransitions}&&elapsed>=750&&__profileChange===null){
          if(!game.replace_capture_contribution()){
            __requestCaptureFrame(loop);
            return;
          }
          __profileChange={driver_elapsed:elapsed/1000,next_capture_index:presented()-__firstPresented,enabled:'scene optics'};
        }
        if(${galeTurn}&&elapsed>=3000&&__windEdit===null){
          game.edit_control('wind.direction',90,timestamp);
          __windEdit={from:0,to:90,driver_elapsed:elapsed/1000,next_capture_index:presented()-__firstPresented};
        }
        if(${handoffCut}&&elapsed>=${captureScale===null?5000:duration*0.45}&&__cameraCut===null){
          game.edit_control('camera.island',8);
          game.mark_capture_camera_cut();
          __cameraCut={from:7,to:8,driver_elapsed:elapsed/1000,next_capture_index:presented()-__firstPresented};
        }
        const wait=${depthTour}&&Math.min(elapsed,${duration}-elapsed)<4000?115:${captureSpacing};
        if((!${shore}||game.frame_ready())&&elapsed-lastOpportunity>=wait&&(!${galePanHitch}||elapsed<400||elapsed>=700)){
          if(${captureScale!==null}){__waterParameters=null;__lensHistory=null;}
          game.frame(${!shore&&(mirrorMotion||surfInspection||dive||galeTurn||captureScale!==null)?'timestamp':`${now}+elapsed`});__opportunities++;lastOpportunity=elapsed;
          if(${Boolean(dock)}&&elapsed-(__dockReadings.at(-1)?.elapsed??-250)>=250){
            game.report();
            const gauges=JSON.parse(game.controls_json()).controls.filter(c=>c.kind==='readout'&&c.key.startsWith('dock.'));
            __dockReadings.push({elapsed,frame:game.frame_info(),gauges:Object.fromEntries(gauges.map(c=>[c.key,c.value]))});
          }
          const edit=__qualityEdits.at(-1);
          if(edit&&!edit.resolved&&presented()>edit.before){
            game.report();
            const rows=JSON.parse(game.controls_json()).controls.find(c=>c.key==='water.quality_status').value;
            const status=Object.fromEntries(rows);
            if(status.Asked===edit.preset&&status.Runs===edit.preset){
              edit.resolved={elapsed,presented:presented(),rows};
            }
          }
          if(${captureScale!==null}&&__waterParameters){
            const serial=Number(/submission=(\\d+)/.exec(game.frame_info())[1]);
            __waterHistoryBySubmission[serial]={...__waterParameters,...__lensHistory};
          }
        }
        if(game.capture_omissions())throw Error('submitted motion observer omitted an image');
        if(elapsed<${duration})__requestCaptureFrame(loop);else {__expected=presented()-__firstPresented;drain();}
      };game.begin_capture();__requestCaptureFrame(loop);`);
    await until(async()=>{
      const {done,faults}=await evaluate('({done:__motionDone,faults:__faults})');
      const observed=[...cdp.faults,...faults];
      assert(!observed.length,JSON.stringify(observed));
      return done;
    },'realtime pan');
    if(dock){
      const samples=await evaluate('__dockReadings');
      assert(samples.length>1&&samples.every(s=>Number.isFinite(s.gauges['dock.volume'])),'missing dock readouts');
      result.shore.readings=samples;
    }
    if(qualityChanges.length){
      result.quality_changes=await evaluate('__qualityEdits');
      assert(result.quality_changes.length===qualityChanges.length&&result.quality_changes.every(edit=>edit.resolved),
        'a live quality choice did not reach a submitted frame with matching Asked and Runs');
    }
    const motionFaults=[...cdp.faults,...await evaluate('__faults')];
    if(liveQuarterTurn){
      result.wind_edit=await evaluate('__windEdit');
      assert(result.wind_edit!==null,'capture did not reach the wind change');
    }
    assert(motionFaults.length===0,JSON.stringify(motionFaults));
    if(handoffCut||historyTransitions||rainMotion==='cut'){
      result.camera_cut=await evaluate('__cameraCut');
      assert(result.camera_cut!==null,'capture did not reach the camera change');
    }
    if(historyTransitions){
      result.profile_change=await evaluate('__profileChange');
      assert(result.profile_change!==null,'capture did not reach the water profile change');
    }
    if(rainMotion==='walk'){
      result.walk_start=await evaluate('__profileChange');
      assert(result.walk_start!==null,'capture did not reach the marker walk');
    }
    if(quarterTurn){
      result.wind_edit=await evaluate('__windEdit');
      assert(result.wind_edit!==null,'capture did not reach the wind change');
    }
    if(mirrorWind){
      result.wind_edits=await evaluate('__mirrorWindEdits');
      result.forcing_uploads=await evaluate('__forcingUploads');
      const [calm,breeze,trade]=result.wind_edits;
      assert(calm?.preset==='calm'&&breeze?.preset==='breeze'&&trade?.preset==='trade','missing live wind edits');
      assert(trade.uploads>breeze.uploads&&result.forcing_uploads.length>trade.uploads,
        'each live forcing transition must reach a submitted GPU upload');
    }
    const count=await evaluate('__motion.length');
    motionExport=await openMotionExport(new URL(url).origin,width*height*4);
    let clockOrigin=shore||dive||rainMotion?undefined:now/1000;
    for(let i=0;i<count;i++){
      const image=await evaluate(`(async()=>{
        const image=__motion[${i}];
        const sent=await fetch(${JSON.stringify(motionExport.url)},{method:'POST',body:image.rgba});
        if(!sent.ok)throw Error('motion export refused the captured frame');
        image.rgba=null;
        return {identity:image.identity,frame:image.frame};
      })()`);
      const rgba=motionExport.take();
      assert(rgba?.length===width*height*4,'motion export returned an incomplete frame');
      image.observation_seconds=Number(/observation=([0-9.]+)/.exec(image.frame)[1]);
      const submitted=frameInfo(image.frame);
      image.history_identity=[submitted.history_current,submitted.history_previous];
      image.render_extent=[submitted.render_width,submitted.render_height];
      if(captureScale!==null)assert(image.render_extent[0]===Math.round(width*captureScale/100)
        && image.render_extent[1]===Math.round(height*captureScale/100),'captured render scale differs');
      if(captureScale!==null){
        const waterHistory=await evaluate(`__waterHistoryBySubmission[${submitted.submission}]??null`);
        assert(waterHistory,'capture has no submitted water parameters');
        Object.assign(image,waterHistory);
      }
      clockOrigin??=image.observation_seconds;
      image.elapsed=image.observation_seconds-clockOrigin;
      assert(rgba.length===width*height*4,'motion extent differs');
      const file=`motion-${String(i).padStart(4,'0')}.png`;await fs.writeFile(path.join(output,file),png(rgba,width,height));result.frames.push({...image,file,sha256_rgba:hash(rgba)});
    }
    await motionExport.close();
    motionExport=null;
    const timestamps=await evaluate('__intervals');result.callback_intervals_ms=timestamps.slice(1).map((v,i)=>v-timestamps[i]);
    result.omissions=await evaluate('__motionOmissions');
    assert(result.omissions===0,'motion contains omissions');
    if(surfInspection||cloudMotion){
      const first=result.frames[0]?.observation_seconds;
      assert(result.frames.every((frame,index)=>index===0||frame.observation_seconds>
        result.frames[index-1].observation_seconds),'surf presentation clock stalled');
      const minimumCoverage=captureScale!==null?duration/1000-0.25:offshore||cloudMotion?20:10;
      assert(result.frames.at(-1)?.observation_seconds-first>=minimumCoverage,'surf motion has incomplete engine time coverage');
      for(const frame of result.frames)frame.elapsed=frame.observation_seconds-first;
    }
    if(shore){
      assert(result.frames.every((f,i)=>!i||f.elapsed>result.frames[i-1].elapsed),'submitted shore clock did not progress');
      assert(result.frames.at(-1)?.elapsed>=duration/1000-0.65,'incomplete elapsed shore motion');
    }
    if(depthTour)assert(result.frames.at(-1)?.elapsed>=duration/1000-0.5,'dive motion has incomplete engine time coverage');
    if(rainMotion){
      assert(result.frames.every((frame,index)=>index===0||frame.elapsed>result.frames[index-1].elapsed),
        'rain presentation clock stalled');
      assert(result.frames.at(-1)?.elapsed>=duration/1000-0.65,'rain motion has incomplete engine time coverage');
      if(rainMotion==='cut'){
        const index=result.camera_cut.next_capture_index;
        const first=result.frames[index], next=result.frames[index+1];
        assert(first?.history_identity[1]===0&&first.water_history_valid===false,
          'rain cut retained reconstruction or water history');
        assert(next?.history_identity[1]===first.history_identity[0]&&next.water_history_valid===true,
          'rain cut did not resume history from the new view');
      }
    }
    const ids=result.frames.map(f=>Number(/submission=([0-9]+)/.exec(f.frame)[1]));
    assert(ids.length>1&&ids.every((v,i)=>i===0||v===ids[i-1]+1),'submitted motion IDs are not contiguous');
    assert(result.frames.every(f=>f.identity.includes('presented=true')),'motion contains an unpresented source');
    result.export_allowance_bytes=exportFrames*width*height*4;
    result.requested_spacing_ms=spacing;
    result.extent=[width,height];
    result.clock_scope='Page requestAnimationFrame timestamps; observer ON, export after the interval. Neither display swaps nor physical cadence.';
  }
  // WP36: the page's water quality choice and the resolved selection it shows, after the
  // status poll that publishes the panel's readouts.
  if(/[?&]quality=/.test(route))result.water_quality=await evaluate(
    'game.report();JSON.parse(game.controls_json()).controls.filter(c=>c.key.startsWith("water.quality"))');
  result.faults=[...cdp.faults,...await evaluate('__faults')];assert(result.faults.length===0,JSON.stringify(result.faults));
  assert(!(await evaluate('document.querySelector("#problems").textContent')),'page reports a problem');
  result.passed=true;
}catch(error){failure=error;result.passed=false;result.error=String(error);}
finally{
  if (cdp?.socket.readyState === WebSocket.OPEN) {
    // The reply only acknowledges shutdown. Killing Chrome at that point
    // can leave the network service writing into a capture being removed.
    // The connection can also close before an acknowledgement arrives.
    void cdp.call('Browser.close').catch(() => {});
    await until(() => chrome.exitCode !== null || chrome.signalCode !== null,
      'Chrome exit after capture', 10000).catch(() => {});
  }
  cdp?.socket.close();
  if (chrome?.exitCode === null && chrome.signalCode === null) chrome.kill();
  if(motionExport)await motionExport.close();
  keepAwake?.kill();
  try{process.kill(-command.pid,'SIGTERM');}catch{}await log.close();
  await fs.writeFile(path.join(output,'run.json'),JSON.stringify(result,null,2)+'\n');
}
console.log(JSON.stringify({passed:result.passed,output,error:result.error}));if(failure)process.exitCode=1;

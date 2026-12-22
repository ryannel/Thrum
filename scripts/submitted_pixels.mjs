import {randomUUID} from 'node:crypto';
import {createServer} from 'node:http';

// Export captured bytes from the submitted image tap. The browser sends
// one image at a time to a loopback endpoint instead of base64 through CDP.
export async function openMotionExport(origin, byteLength) {
  const route=`/${randomUUID()}`;
  let received=null;
  const server=createServer(async(req,res)=>{
    if(req.method!=='POST'||req.url!==route||req.headers.origin!==origin||received!==null){
      res.writeHead(404).end();return;
    }
    res.setHeader('Access-Control-Allow-Origin',origin);
    const chunks=[];
    let size=0;
    try{
      for await(const chunk of req){
        size+=chunk.length;
        if(size>byteLength){res.writeHead(413).end();return;}
        chunks.push(chunk);
      }
    }catch{
      res.writeHead(400).end();return;
    }
    if(size!==byteLength){res.writeHead(400).end();return;}
    received=Buffer.concat(chunks,byteLength);
    res.writeHead(204).end();
  });
  await new Promise((resolve,reject)=>{
    server.once('error',reject);
    server.listen(0,'127.0.0.1',resolve);
  });
  return {
    url:`http://127.0.0.1:${server.address().port}${route}`,
    take(){const rgba=received;received=null;return rgba;},
    close(){return new Promise(resolve=>server.close(resolve));},
  };
}

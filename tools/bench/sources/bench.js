const fs=require('node:fs');const mode=process.argv[2],n=Number(process.argv[3]);let sum=0;
if(mode==='startup'){console.log('42 0');process.exit(0)}
const start=process.hrtime.bigint();
if(mode==='fib'){let a=0,b=1;for(let i=0;i<n;i++){const t=(a+b)%1000000007;a=b;b=t}sum=a}
else if(mode==='prime'){for(let x=2;x<=n;x++){let prime=true;for(let d=2;d*d<=x;d++)if(x%d===0){prime=false;break}sum+=Number(prime)}}
else if(mode==='sort'){const a=[];let seed=1;for(let i=0;i<n;i++){seed=(seed*1664525+1013904223)%2147483647;a.push(seed%100000)}for(let i=1;i<n;i++){const v=a[i];let j=i;while(j>0&&a[j-1]>v){a[j]=a[j-1];j--}a[j]=v}for(let i=0;i<n;i++)sum=(sum+a[i]*(i+1))%1000000007}
else if(mode==='matrix'){const c=new Array(n*n).fill(0);for(let i=0;i<n;i++)for(let k=0;k<n;k++)for(let j=0;j<n;j++)c[i*n+j]+=((i+3*k)%17)*((7*k+j)%19);for(let i=0;i<c.length;i++)sum=(sum+c[i]*(i+1))%1000000007}
else if(mode==='string'){const s='a,b,c,d,e,f,g,h,i,j,k,l,m,n,o,p,q,r,s,t';for(let i=0;i<n;i++)sum+=s.split(',').length}
else if(mode==='file'){for(let i=0;i<n;i++)sum+=fs.readFileSync(process.argv[4]).length}
else throw new Error(mode);
console.log(`${sum} ${Number((process.hrtime.bigint()-start)/1000n)}`);

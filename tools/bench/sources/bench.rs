use std::{env,fs,time::Instant};
fn main(){let argv:Vec<String>=env::args().collect();let mode=argv[1].as_str();let n:usize=argv[2].parse().unwrap();if mode=="startup"{println!("42 0");return}let start=Instant::now();let mut sum:i64=0;
match mode{
"fib"=>{let(mut a,mut b)=(0i64,1i64);for _ in 0..n{let t=(a+b)%1000000007;a=b;b=t}sum=a},
"prime"=>{for x in 2..=n{let mut prime=true;let mut d=2;while d*d<=x{if x%d==0{prime=false;break}d+=1}sum+=i64::from(prime)}},
"sort"=>{let mut seed=1i64;let mut a=Vec::with_capacity(n);for _ in 0..n{seed=(seed*1664525+1013904223)%2147483647;a.push(seed%100000)}for i in 1..n{let v=a[i];let mut j=i;while j>0&&a[j-1]>v{a[j]=a[j-1];j-=1}a[j]=v}for(i,v)in a.iter().enumerate(){sum=(sum+v*(i as i64+1))%1000000007}},
"matrix"=>{let mut c=vec![0i64;n*n];for i in 0..n{for k in 0..n{for j in 0..n{c[i*n+j]+=(((i+3*k)%17)*((7*k+j)%19))as i64}}}for(i,v)in c.iter().enumerate(){sum=(sum+v*(i as i64+1))%1000000007}},
"string"=>{let s="a,b,c,d,e,f,g,h,i,j,k,l,m,n,o,p,q,r,s,t";for _ in 0..n{let parts:Vec<&str>=s.split(',').collect();sum+=parts.len()as i64}},
"file"=>{for _ in 0..n{sum+=fs::read(&argv[3]).unwrap().len()as i64}},
_=>panic!("unsupported workload")}
println!("{} {}",sum,start.elapsed().as_micros());}

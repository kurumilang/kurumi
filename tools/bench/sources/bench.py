import sys
from time import perf_counter_ns
mode,n=sys.argv[1],int(sys.argv[2]); total=0
if mode=='startup': print('42 0');sys.exit()
start=perf_counter_ns()
if mode=='fib':
 a,b=0,1
 for _ in range(n): a,b=b,(a+b)%1000000007
 total=a
elif mode=='prime':
 for x in range(2,n+1):
  prime=True
  d=2
  while d*d<=x:
   if x%d==0: prime=False;break
   d+=1
  total+=prime
elif mode=='sort':
 seed=1;values=[]
 for _ in range(n):
  seed=(seed*1664525+1013904223)%2147483647
  values.append(seed%100000)
 for i in range(1,n):
  v=values[i];j=i
  while j>0 and values[j-1]>v: values[j]=values[j-1];j-=1
  values[j]=v
 for i,v in enumerate(values): total=(total+v*(i+1))%1000000007
elif mode=='matrix':
 c=[0]*(n*n)
 for i in range(n):
  for k in range(n):
   for j in range(n): c[i*n+j]+=((i+3*k)%17)*((7*k+j)%19)
 for i,v in enumerate(c): total=(total+v*(i+1))%1000000007
elif mode=='string':
 s='a,b,c,d,e,f,g,h,i,j,k,l,m,n,o,p,q,r,s,t'
 for _ in range(n): total+=len(s.split(','))
elif mode=='file':
 for _ in range(n):
  with open(sys.argv[3],'rb') as f: total+=len(f.read())
else: raise ValueError(mode)
print(total,(perf_counter_ns()-start)//1000)

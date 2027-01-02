#define _POSIX_C_SOURCE 200809L
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
static long long us(struct timespec a,struct timespec b){return (b.tv_sec-a.tv_sec)*1000000LL+(b.tv_nsec-a.tv_nsec)/1000;}
int main(int argc,char **argv){
 if(argc<3)return 2;
 const char *mode=argv[1];long n=atol(argv[2]),sum=0;
 if(!strcmp(mode,"startup")){puts("42 0");return 0;}
 struct timespec start,end;clock_gettime(CLOCK_MONOTONIC,&start);
 if(!strcmp(mode,"fib")){long a=0,b=1;for(long i=0;i<n;i++){long t=(a+b)%1000000007;a=b;b=t;}sum=a;}
 else if(!strcmp(mode,"prime")){for(long x=2;x<=n;x++){int prime=1;for(long d=2;d*d<=x;d++)if(x%d==0){prime=0;break;}sum+=prime;}}
 else if(!strcmp(mode,"sort")){long *a=(long*)malloc(n*sizeof(long));if(!a)return 3;long seed=1;for(long i=0;i<n;i++){seed=(seed*1664525+1013904223)%2147483647;a[i]=seed%100000;}for(long i=1;i<n;i++){long v=a[i],j=i;while(j>0&&a[j-1]>v){a[j]=a[j-1];j--;}a[j]=v;}for(long i=0;i<n;i++)sum=(sum+a[i]*(i+1))%1000000007;free(a);}
 else if(!strcmp(mode,"matrix")){long *c=(long*)calloc(n*n,sizeof(long));if(!c)return 3;for(long i=0;i<n;i++)for(long k=0;k<n;k++)for(long j=0;j<n;j++)c[i*n+j]+=((i+3*k)%17)*((7*k+j)%19);for(long i=0;i<n*n;i++)sum=(sum+c[i]*(i+1))%1000000007;free(c);}
 else if(!strcmp(mode,"string")){const char *s="a,b,c,d,e,f,g,h,i,j,k,l,m,n,o,p,q,r,s,t";for(long i=0;i<n;i++){char copy[64];strcpy(copy,s);char *save=0,*part=strtok_r(copy,",",&save);while(part){sum++;part=strtok_r(0,",",&save);}}}
 else if(!strcmp(mode,"file")){if(argc<4)return 2;for(long i=0;i<n;i++){FILE *f=fopen(argv[3],"rb");if(!f)return 3;char buf[16384];size_t k;while((k=fread(buf,1,sizeof(buf),f))>0)sum+=k;fclose(f);}}
 else return 2;
 clock_gettime(CLOCK_MONOTONIC,&end);printf("%ld %lld\n",sum,us(start,end));return 0;
}

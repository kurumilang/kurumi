package main
import("fmt";"os";"strconv";"strings";"time")
func main(){mode:=os.Args[1];n,_:=strconv.Atoi(os.Args[2]);if mode=="startup"{fmt.Println("42 0");return};start:=time.Now();var sum int64
switch mode{
case "fib":var a,b int64=0,1;for i:=0;i<n;i++{a,b=b,(a+b)%1000000007};sum=a
case "prime":for x:=2;x<=n;x++{prime:=true;for d:=2;d*d<=x;d++{if x%d==0{prime=false;break}};if prime{sum++}}
case "sort":seed:=int64(1);a:=make([]int64,n);for i:=range a{seed=(seed*1664525+1013904223)%2147483647;a[i]=seed%100000};for i:=1;i<n;i++{v:=a[i];j:=i;for j>0&&a[j-1]>v{a[j]=a[j-1];j--};a[j]=v};for i,v:=range a{sum=(sum+v*int64(i+1))%1000000007}
case "matrix":c:=make([]int64,n*n);for i:=0;i<n;i++{for k:=0;k<n;k++{for j:=0;j<n;j++{c[i*n+j]+=int64(((i+3*k)%17)*((7*k+j)%19))}}};for i,v:=range c{sum=(sum+v*int64(i+1))%1000000007}
case "string":s:="a,b,c,d,e,f,g,h,i,j,k,l,m,n,o,p,q,r,s,t";for i:=0;i<n;i++{sum+=int64(len(strings.Split(s,",")))}
case "file":for i:=0;i<n;i++{data,err:=os.ReadFile(os.Args[3]);if err!=nil{panic(err)};sum+=int64(len(data))}
};fmt.Printf("%d %d\n",sum,time.Since(start).Microseconds())}

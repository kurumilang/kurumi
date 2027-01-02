#define _GNU_SOURCE
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
static long long us(struct timespec a,struct timespec b){return (b.tv_sec-a.tv_sec)*1000000LL+(b.tv_nsec-a.tv_nsec)/1000;}
int main(int argc,char **argv){
 if(argc<5)return 2;
 struct timespec a,b;clock_gettime(CLOCK_MONOTONIC,&a);
 pid_t pid=fork();if(pid<0)return 3;
 if(pid==0){
  int out=open(argv[1],O_WRONLY|O_CREAT|O_TRUNC,0600),err=open(argv[2],O_WRONLY|O_CREAT|O_TRUNC,0600);
  if(out<0||err<0)return 4;
  dup2(out,1);dup2(err,2);close(out);close(err);
  execvp(argv[3],&argv[3]);perror("execvp");_exit(127);
 }
 int status;struct rusage usage;
 if(wait4(pid,&status,0,&usage)<0)return 5;
 clock_gettime(CLOCK_MONOTONIC,&b);
 printf("%lld %ld %d\n",us(a,b),usage.ru_maxrss,WIFEXITED(status)?WEXITSTATUS(status):128);
 return 0;
}

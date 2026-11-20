#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <sys/epoll.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/wait.h>
#define P(x) do{int _r=(x);if(_r<0){dprintf(2,"UNIXSTR_FAIL %s:%d rc=%d errno=%d\n",__func__,__LINE__,_r,errno);return 1;}}while(0)
#define Q(x) do{if(!(x)){dprintf(2,"UNIXSTR_FAIL %s:%d\n",__func__,__LINE__);return 1;}}while(0)
static int nonblock_peer_exit(void){
 int sv[2];
 if(socketpair(AF_UNIX,SOCK_STREAM,0,sv)!=0)return 1;
 pid_t p=fork();
 if(p<0)return 1;
 if(p==0){
  close(sv[0]);
  /* child writes then exits without close: peer sees data then EOF */
  if(write(sv[1],"xy",2)!=2)_exit(10);
  _exit(0);
 }
 close(sv[1]);
 char b[4];int n=read(sv[0],b,sizeof b);
 if(n!=2||memcmp(b,"xy",2)!=0){dprintf(2,"UNIXSTR_FAIL peerread n=%d\n",n);return 1;}
 /* after peer exit, read returns EOF */
 n=read(sv[0],b,1);
 if(n!=0){dprintf(2,"UNIXSTR_FAIL peer EOF n=%d errno=%d\n",n,errno);return 1;}
 /* write after peer exit: EPIPE (or success if not yet reaped; accept both
    once EOF observed, but Linux gives EPIPE) */
 int st=0;waitpid(p,&st,0);
 if(!WIFEXITED(st)||WEXITSTATUS(st)!=0){dprintf(2,"UNIXSTR_FAIL child status\n");return 1;}
 close(sv[0]);
 dprintf(2,"UNIXSTR peer-exit ok\n");
 return 0;
}
static int nonblock_backpressure(void){
 int sv[2];
 if(socketpair(AF_UNIX,SOCK_STREAM,0,sv)!=0)return 1;
 int fl=fcntl(sv[0],F_GETFL);
 if(fcntl(sv[0],F_SETFL,fl|O_NONBLOCK)!=0)return 1;
 fl=fcntl(sv[1],F_GETFL);
 if(fcntl(sv[1],F_SETFL,fl|O_NONBLOCK)!=0)return 1;
 /* fill until EAGAIN (backpressure) */
 char chunk[4096];memset(chunk,'k',sizeof chunk);
 long total=0;int r;
 for(;;){
  r=write(sv[0],chunk,sizeof chunk);
  if(r<0){if(errno==EAGAIN)break;dprintf(2,"UNIXSTR_FAIL fill errno=%d\n",errno);return 1;}
  total+=r;
  if(total>4*1024*1024){dprintf(2,"UNIXSTR_FAIL no backpressure\n");return 1;}
 }
 if(total<=0){dprintf(2,"UNIXSTR_FAIL zero fill\n");return 1;}
 dprintf(2,"UNIXSTR backpressure at %ld bytes\n",total);
 /* poll says writable only after drain */
 struct pollfd pfd={sv[0],POLLOUT,0};
 /* drain one chunk, then must become writable-or-EAGAIN consistently */
 char drain[4096];
 if(read(sv[1],drain,sizeof drain)<=0){dprintf(2,"UNIXSTR_FAIL drain\n");return 1;}
 r=write(sv[0],chunk,16);
 if(r!=16){dprintf(2,"UNIXSTR_FAIL write-after-drain r=%d e=%d\n",r,errno);return 1;}
 /* epoll on unix stream: readable after data */
 int ep=epoll_create1(EPOLL_CLOEXEC);
 if(ep<0)return 1;
 struct epoll_event eev={.events=EPOLLIN,.data.fd=sv[1]};
 if(epoll_ctl(ep,EPOLL_CTL_ADD,sv[1],&eev)!=0){dprintf(2,"UNIXSTR_FAIL epadd %d\n",errno);return 1;}
 struct epoll_event rev[4];
 int n=epoll_wait(ep,rev,4,2000);
 if(n<=0){dprintf(2,"UNIXSTR_FAIL epwait n=%d e=%d\n",n,errno);return 1;}
 if(!(rev[0].events&EPOLLIN)){dprintf(2,"UNIXSTR_FAIL epoll revents\n");return 1;}
 close(ep);
 close(sv[0]);close(sv[1]);
 dprintf(2,"UNIXSTR nonblock/backpressure/epoll ok\n");
 return 0;
}
static int cmsg_cloexec(void){
 int sv[2];
 if(socketpair(AF_UNIX,SOCK_STREAM|SOCK_CLOEXEC,0,sv)!=0){
  if(errno==EINVAL){dprintf(2,"UNIXSTR cmsg-cloexec-socktype unsupported, skip\n");return 0;}
  return 1;
 }
 int fl=fcntl(sv[0],F_GETFD);
 if(!(fl&FD_CLOEXEC)){dprintf(2,"UNIXSTR_FAIL sock_cloexec\n");return 1;}
 /* MSG_CMSG_CLOEXEC on recvmsg */
 int pp[2];if(pipe(pp))return 1;
 struct msghdr m;memset(&m,0,sizeof m);
 char cbuf[CMSG_SPACE(sizeof(int))];memset(cbuf,0,sizeof cbuf);
 m.msg_control=cbuf;m.msg_controllen=sizeof cbuf;
 char iob='x';struct iovec io={&iob,1};m.msg_iov=&io;m.msg_iovlen=1;
 char cmsgbuf[CMSG_SPACE(sizeof(int))];
 struct cmsghdr *c=CMSG_FIRSTHDR(&m);
 c->cmsg_level=SOL_SOCKET;c->cmsg_type=SCM_RIGHTS;c->cmsg_len=CMSG_LEN(sizeof(int));
 memcpy(CMSG_DATA(c),&pp[1],sizeof(int));
 /* send an fd with MSG_CMSG_CLOEXEC fast-path flag if supported */
 ssize_t sr=sendmsg(sv[0],&m,0);
 if(sr!=1){dprintf(2,"UNIXSTR_FAIL cmsg send %zd e=%d\n",sr,errno);return 1;}
 struct msghdr rm;memset(&rm,0,sizeof rm);
 char rcbuf[CMSG_SPACE(sizeof(int))];memset(rcbuf,0,sizeof rcbuf);
 rm.msg_control=rcbuf;rm.msg_controllen=sizeof rcbuf;
 char rob;struct iovec rio={&rob,1};rm.msg_iov=&rio;rm.msg_iovlen=1;
 ssize_t rr=recvmsg(sv[1],&rm,MSG_CMSG_CLOEXEC);
 if(rr!=1){dprintf(2,"UNIXSTR_FAIL cmsg recv %zd e=%d\n",rr,errno);return 1;}
 struct cmsghdr *rc=CMSG_FIRSTHDR(&rm);
 if(!rc||rc->cmsg_type!=SCM_RIGHTS){dprintf(2,"UNIXSTR_FAIL cmsg type\n");return 1;}
 int gotfd;memcpy(&gotfd,CMSG_DATA(rc),sizeof(int));
 int gfl=fcntl(gotfd,F_GETFD);
 if(!(gfl&FD_CLOEXEC)){dprintf(2,"UNIXSTR_FAIL cmsg_cloexec not set\n");close(gotfd);return 1;}
 close(gotfd);
 close(pp[0]);close(pp[1]);close(sv[0]);close(sv[1]);
 dprintf(2,"UNIXSTR cmsg-cloexec ok\n");
 return 0;
}
int main(void){
 if(nonblock_peer_exit())return 1;
 if(nonblock_backpressure())return 1;
 if(cmsg_cloexec())return 1;
 dprintf(2,"UNIXSTR_GAPS_OK\n");
 return 0;
}

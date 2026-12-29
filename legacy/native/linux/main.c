// Stable GTK3/WebKitGTK 4.1 C ABI subset. No system configuration changes.
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <limits.h>
#include <stdint.h>
typedef void *Ptr;
typedef unsigned long XID;
extern int gtk_init_check(int*,char***);
extern Ptr gtk_window_new(int),webkit_web_view_new(void),gtk_widget_get_window(Ptr);
extern void gtk_window_fullscreen(Ptr),gtk_window_set_decorated(Ptr,int),gtk_window_set_title(Ptr,const char*);
extern void gtk_widget_show_all(Ptr),gtk_widget_realize(Ptr),gtk_container_add(Ptr,Ptr);
extern void gtk_window_set_default_size(Ptr,int,int),gtk_main(void),gtk_main_quit(void);
extern void webkit_web_view_load_uri(Ptr,const char*),g_free(Ptr);
extern char *g_filename_to_uri(const char*,const char*,Ptr);
extern unsigned long g_signal_connect_data(Ptr,const char*,void(*)(void),Ptr,Ptr,int);
extern int gdk_event_get_keyval(Ptr,unsigned*);
extern Ptr gdk_display_get_default(void),gdk_x11_display_get_xdisplay(Ptr);
extern XID gdk_x11_window_get_xid(Ptr);
extern int XReparentWindow(Ptr,XID,XID,int,int),XGetGeometry(Ptr,XID,XID*,int*,int*,unsigned*,unsigned*,unsigned*,unsigned*);
#define ON(w,s,f) g_signal_connect_data(w,s,(void(*)(void))f,NULL,NULL,0)
static int key(Ptr widget,Ptr event,Ptr data){
 unsigned code=0;
 if(gdk_event_get_keyval(event,&code)&&code==0xff1b){gtk_main_quit();return 1;}
 return 0;
}
static void loaded(Ptr web,int state,Ptr data){
 if(state==3&&getenv("MATH_TEST"))puts("Loaded");
}
int main(int argc,char **argv){
 char path[PATH_MAX],*parent=getenv("XSCREENSAVER_WINDOW");
 int windowed=argc>1&&!strcmp(argv[1],"--window");
 if(windowed)parent=NULL;
 if(parent)setenv("GDK_BACKEND","x11",1);
 ssize_t len=readlink("/proc/self/exe",path,sizeof(path)-1);
 if(len<0||len>=PATH_MAX-20)return 2;
 path[len]=0;strcpy(strrchr(path,'/')+1,"preview.html");
 if(access(path,R_OK)||!gtk_init_check(&argc,&argv)){fprintf(stderr,"Missing scene or display\n");return 2;}
 Ptr win=gtk_window_new(0),web=webkit_web_view_new();
 gtk_window_set_title(win,"Math Screensaver");
 gtk_container_add(win,web);
 gtk_window_set_decorated(win,windowed);
 ON(win,"destroy",gtk_main_quit);ON(win,"key-press-event",key);
 ON(web,"load-changed",loaded);
 if(parent){
  char *end;XID target=strtoul(parent,&end,0),root;
  unsigned w,h,b,d;int x,y;
  Ptr display=gdk_x11_display_get_xdisplay(gdk_display_get_default());
  if(!target||*end||!XGetGeometry(display,target,&root,&x,&y,&w,&h,&b,&d))return 3;
  gtk_window_set_default_size(win,w,h);gtk_widget_realize(win);
  XReparentWindow(display,gdk_x11_window_get_xid(gtk_widget_get_window(win)),target,0,0);
 }else if(windowed)gtk_window_set_default_size(win,1024,640);
 else gtk_window_fullscreen(win);
 char *uri=g_filename_to_uri(path,NULL,NULL);
 webkit_web_view_load_uri(web,uri);g_free(uri);
 gtk_widget_show_all(win);gtk_main();return 0;
}

package org.jwvd.portability.qa;
import java.util.*;
final class SubtitleBatch {
 static final class Item {final String name,url;Item(String n,String u){name=n;url=u;}}
 static String nameFor(String video){String n=video;int dot=n.lastIndexOf('.');if(dot>0)n=n.substring(0,dot);return MediaPolicy.safeName(n)+".srt";}
 static String normalizedName(String name){return java.text.Normalizer.normalize(name,java.text.Normalizer.Form.NFC).toLowerCase(Locale.ROOT);}
 static boolean exists(Set<String> names,String srt){String n=normalizedName(srt);return names.contains(n)||names.contains(n.substring(0,n.length()-4)+".vtt");}
 static boolean inPeriod(String published,String updated,String min,int kind){
   boolean p=published!=null&&published.matches("[0-9]{4}-[0-9]{2}-[0-9]{2}.*")&&published.substring(0,10).compareTo(min)>=0;
   boolean u=updated!=null&&updated.matches("[0-9]{4}-[0-9]{2}-[0-9]{2}.*")&&updated.substring(0,10).compareTo(min)>=0;
   return kind==1?p:kind==2?u:p||u;
 }
 static boolean safeSubtitleName(String name){return name!=null&&name.endsWith(".srt")&&name.equals(nameFor(name))&&!name.equals(".srt");}
}

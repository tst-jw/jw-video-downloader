package org.jwvd.portability.qa;
import java.util.*;
public class PolicyTest {
 public static void main(String[] args) {
  String url="https://cfp2.jw-cdn.org/a/test.mp4";
  if(!MediaPolicy.trusted(url)||MediaPolicy.trusted("https://jw-cdn.org.evil.test/a")||MediaPolicy.trusted("http://jw.org")||MediaPolicy.trusted("https://a@jw.org/a"))throw new AssertionError("HTTPS");
  List<MediaPolicy.VideoFile> f=Arrays.asList(new MediaPolicy.VideoFile("240p",url,"","",1,false),new MediaPolicy.VideoFile("720p",url,"","",1,false),new MediaPolicy.VideoFile("1080p",url,"","",1,true));
  if(!MediaPolicy.pick(f,480,false).label.equals("240p")||!MediaPolicy.pick(f,720,false).label.equals("720p")||!MediaPolicy.pick(f,240,true).label.equals("1080p"))throw new AssertionError("quality");
  if(!MediaPolicy.safeName("../a/b").equals(".._a_b"))throw new AssertionError("name");
  System.out.println("PASS: URL policy, quality fallback, filename");
 }
}

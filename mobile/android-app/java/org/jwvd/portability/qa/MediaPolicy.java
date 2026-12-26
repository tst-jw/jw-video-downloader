package org.jwvd.portability.qa;
import java.net.URI;
import java.util.*;
final class MediaPolicy {
    static boolean trusted(String url) {
        try {
            URI u = new URI(url);
            String h = u.getHost();
            return "https".equalsIgnoreCase(u.getScheme()) && u.getUserInfo()==null &&
                (u.getPort()==-1 || u.getPort()==443) && h!=null &&
                (h.equalsIgnoreCase("jw.org") || h.toLowerCase(Locale.ROOT).endsWith(".jw.org") ||
                 h.equalsIgnoreCase("jw-cdn.org") || h.toLowerCase(Locale.ROOT).endsWith(".jw-cdn.org"));
        } catch(Exception e) { return false; }
    }
    static int height(String label) {
        try { return Integer.parseInt(label.replaceAll("[^0-9]","")); }
        catch(NumberFormatException e) { return 0; }
    }
    static class VideoFile {
        final String label,url,md5,subtitle; final long size; final boolean subtitled;
        VideoFile(String label,String url,String md5,String subtitle,long size,boolean subtitled){
            this.label=label;this.url=url;this.md5=md5;this.subtitle=subtitle;this.size=size;this.subtitled=subtitled;
        }
    }
    static VideoFile pick(List<VideoFile> files,int quality,boolean subtitled) {
        List<VideoFile> valid=new ArrayList<>();
        boolean preferred=false;
        for(VideoFile f:files) if(trusted(f.url) && height(f.label)>0){valid.add(f);if(f.subtitled==subtitled)preferred=true;}
        VideoFile lower=null,lowest=null;
        for(VideoFile f:valid){
            if(preferred && f.subtitled!=subtitled)continue;
            int h=height(f.label);
            if(lowest==null || h<height(lowest.label))lowest=f;
            if(h<=quality && (lower==null || h>height(lower.label)))lower=f;
        }
        return lower!=null?lower:lowest;
    }
    static String safeName(String title) {
        String s=title.replaceAll("[\\\\/:*?\"<>|\\p{Cntrl}]","_").trim();
        if(s.isEmpty()||s.equals(".")||s.equals("..")) s="video";
        return s.length()>100?s.substring(0,100):s;
    }
}

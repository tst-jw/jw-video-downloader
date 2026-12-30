package org.jwvd.portability.qa;
import java.net.*;
import java.util.*;
import java.text.Normalizer;
final class LibraryTools {
    static String normalized(String s){return Normalizer.normalize(s,Normalizer.Form.NFD).replaceAll("\\p{M}","").toLowerCase(Locale.ROOT);}
    static boolean matches(String title,String query){
        String t=normalized(title);
        for(String word:normalized(query).trim().split("\\s+")){
            if(word.isEmpty())continue;
            if(!word.contains("*")){if(!t.contains(word))return false;continue;}
            if(word.length()>80)return false;
            StringBuilder pattern=new StringBuilder();for(String p:word.split("\\*",-1)){if(pattern.length()>0)pattern.append("[\\p{L}\\p{N}]*");pattern.append(java.util.regex.Pattern.quote(p));}
            if(!java.util.regex.Pattern.compile("(?<![\\p{L}\\p{N}])"+pattern+"(?![\\p{L}\\p{N}])").matcher(t).find())return false;
        }
        return true;
    }
    static String finder(String lang,String key){if(!lang.matches("[A-Za-z0-9_-]{1,160}")||!key.matches("[A-Za-z0-9_-]{1,160}"))return "";return "https://www.jw.org/finder?wtlocale="+lang+"&lank="+key+"&srcid=share";}
    static class Link {final String lang,key;final boolean category;Link(String l,String k,boolean c){lang=l;key=k;category=c;}}
    static Link parse(String raw,String fallback) throws Exception {
        URI u=new URI(raw.trim());
        if(!MediaPolicy.trusted(raw)||u.getHost()==null||!(u.getHost().equalsIgnoreCase("jw.org")||u.getHost().toLowerCase(Locale.ROOT).endsWith(".jw.org")))throw new IllegalArgumentException("Lien JW.org requis");
        Map<String,String> q=new HashMap<>();
        if(u.getRawQuery()!=null)for(String part:u.getRawQuery().split("&")){String[] a=part.split("=",2);if(a.length==2)q.put(URLDecoder.decode(a[0],"UTF-8"),URLDecoder.decode(a[1],"UTF-8"));}
        String l=q.containsKey("wtlocale")?q.get("wtlocale").toUpperCase(Locale.ROOT):fallback;
        String k=q.get("lank");boolean category=false;
        if(k==null&&u.getFragment()!=null){String fragment=u.getFragment();int i=fragment.indexOf("/categories/");if(i>=0){k=fragment.substring(i+12).split("[/?]",2)[0];category=true;}}
        if(k==null||!k.matches("[A-Za-z0-9_-]{1,160}")||!l.matches("[A-Za-z0-9_-]{1,160}"))throw new IllegalArgumentException("Lien vidéo ou catégorie reconnu requis");
        return new Link(l,k,category);
    }
    static String csv(String v){if(!v.isEmpty()&&"=+@-\t\r\n".indexOf(v.charAt(0))>=0)v="'"+v;return "\""+v.replace("\"","\"\"")+"\"";}

    static String export(String lang,List<CatalogClient.Entry> entries,int quality,boolean subtitled){
        StringBuilder s=new StringBuilder("\uFEFFTitre;Langue;Qualité;Taille;Publication;Mise à jour;Lien JW.org\r\n");
        for(CatalogClient.Entry e:entries){MediaPolicy.VideoFile f=MediaPolicy.pick(e.files,quality,subtitled);if(f==null)continue;
            for(String v:new String[]{e.title,lang,f.label,Long.toString(f.size),e.published,e.updated,finder(lang,e.natural)})s.append(csv(v)).append(';');
            s.setLength(s.length()-1);s.append("\r\n");
        }
        return s.toString();
    }
    static String fileCode(String name){
        try{URI u=new URI(name);if(u.getScheme()!=null)name=u.getPath();}catch(Exception ignored){}
        int slash=Math.max(name.lastIndexOf('/'),name.lastIndexOf('\\'));String leaf=name.substring(slash+1);
        int dot=leaf.lastIndexOf('.');return (dot>0?leaf.substring(0,dot):leaf).toLowerCase(Locale.ROOT);
    }
    static class Match { final CatalogClient.Entry entry;final MediaPolicy.VideoFile file; Match(CatalogClient.Entry e,MediaPolicy.VideoFile f){entry=e;file=f;} }
    static Map<String,List<Match>> fileIndex(List<CatalogClient.Entry> list){
        Map<String,List<Match>> out=new HashMap<>();
        for(CatalogClient.Entry e:list)for(MediaPolicy.VideoFile f:e.files){
            String key=fileCode(f.url);if(key.isEmpty())continue;
            List<Match> matches=out.get(key);if(matches==null){matches=new ArrayList<>();out.put(key,matches);}
            matches.add(new Match(e,f));
        }
        return out;
    }
    static Match identify(Map<String,List<Match>> index,String filename,long size){
        String code=fileCode(filename);List<Match> options=index.get(code);
        if(options==null&&code.endsWith(")")){int start=code.lastIndexOf(" (");if(start>=0){String inner=code.substring(start+2,code.length()-1);if(inner.matches("[a-z0-9_-]{1,160}"))options=index.get(inner);}}
        if(options==null)return null;Match found=null;
        for(Match m:options){if(size>0&&m.file.size>0&&size!=m.file.size)continue;
            if(found!=null&&(!found.entry.key.equals(m.entry.key)||!found.file.md5.equals(m.file.md5)))return null;found=m;}
        return found;
    }
    static String organizedCategory(CatalogClient.Entry e){return MediaPolicy.safeName(e.category.isEmpty()?"Autres vidéos":e.category);}
    static String organizedName(Match m){return MediaPolicy.safeName(m.entry.title)+"-"+MediaPolicy.safeName(m.file.label)+".mp4";}
    static List<String> organizedFolders(CatalogClient.Entry e,int mode,String template,String lang){
        List<String> source=e.categoryPath.isEmpty()?Collections.singletonList("Autres vidéos"):e.categoryPath;
        List<String> result=new ArrayList<>();
        if(mode==0)result.add(androidFreeJoin(source,", "));
        else if(mode==1)result.addAll(source);
        else if(mode==2)result.add(source.get(0));
        else if(mode==4){
            String year=e.published.length()>=4?e.published.substring(0,4):"Sans année";
            for(String part:template.replace((char)92,(char)47).split("/+")){
                String value=part.replace("{Catégorie}",source.get(0)).replace("{Sous-catégorie}",source.size()>1?source.get(1):"Autres").replace("{Année}",year).replace("{Langue}",lang).replace("{Chemin}",androidFreeJoin(source,", "));
                if(!value.trim().isEmpty())result.add(value);
            }
            if(result.size()>8)throw new IllegalArgumentException("8 niveaux maximum");
        }
        List<String> safe=new ArrayList<>();for(String part:result)safe.add(MediaPolicy.safeName(part));return safe;
    }
    static String androidFreeJoin(List<String> terms,String sep){StringBuilder b=new StringBuilder();for(String t:terms){if(b.length()>0)b.append(sep);b.append(t);}return b.toString();}
    static String organizedName(Match m,boolean original){
        String path=URI.create(m.file.url).getPath();String leaf=path.substring(path.lastIndexOf('/')+1);
        String code=leaf.toLowerCase(Locale.ROOT).endsWith(".mp4")?leaf.substring(0,leaf.length()-4):leaf;
        if(original)return MediaPolicy.safeName(code)+".mp4";
        return MediaPolicy.safeName(m.entry.title)+" ("+MediaPolicy.safeName(code)+").mp4";
    }
    static boolean protectedFolder(String description){
        try{description=URLDecoder.decode(description,"UTF-8");}catch(Exception ignored){}
        String s=normalized(description).replaceAll("[^a-z0-9]","");
        return s.contains("jwlibrary")||s.contains("orgjw");
    }
}

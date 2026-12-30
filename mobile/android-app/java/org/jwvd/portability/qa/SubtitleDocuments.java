package org.jwvd.portability.qa;
import android.graphics.*;
import android.graphics.pdf.PdfDocument;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.zip.*;
import java.util.regex.*;
final class SubtitleDocuments {
 static final int LIMIT=16*1024*1024;
 static List<String> paragraphs(byte[] bytes,boolean times)throws IOException{
  if(bytes.length>LIMIT)throw new IOException("Sous-titres trop volumineux");
  String input=new String(bytes,StandardCharsets.UTF_8).replace("\uFEFF","").replace("\r\n","\n").replace('\r','\n');
  Pattern timeline=Pattern.compile("^((?:[0-9]{2,}:)?[0-9]{2}:[0-9]{2}[,.][0-9]{3})\\s+-->\\s+((?:[0-9]{2,}:)?[0-9]{2}:[0-9]{2}[,.][0-9]{3})(?:\\s.*)?$");
  List<String> rows=new ArrayList<>();
  for(String block:input.split("\\n[ \\t]*\\n")){
   String[] lines=block.split("\\n");for(int i=0;i<lines.length;i++){Matcher m=timeline.matcher(lines[i].trim());if(!m.matches())continue;
    StringBuilder body=new StringBuilder();for(int j=i+1;j<lines.length;j++)body.append(lines[j]).append(' ');
    String text=body.toString().replaceAll("(?i)</?(?:i|b|u)>","").trim();
    if(!text.isEmpty())rows.add((times?m.group(1)+" – "+m.group(2)+"   ":"")+text);break;
   }
   if(rows.size()>20000)throw new IOException("Trop de sous-titres");
  }
  if(rows.isEmpty())throw new IOException("Aucun sous-titre valide");
  return rows;
 }
 static String xml(String s){return s.replace("&","&amp;").replace("<","&lt;").replace(">","&gt;").replaceAll("[\\x00-\\x08\\x0B\\x0C\\x0E-\\x1F]","");}
 static void entry(ZipOutputStream zip,String path,String text)throws IOException{zip.putNextEntry(new ZipEntry(path));zip.write(text.getBytes(StandardCharsets.UTF_8));zip.closeEntry();}
 static void docx(File out,String title,List<String> rows)throws IOException{
  StringBuilder doc=new StringBuilder("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>");
  doc.append("<w:p><w:r><w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr><w:t>").append(xml(title)).append("</w:t></w:r></w:p>");
  for(String row:rows)doc.append("<w:p><w:r><w:t xml:space=\"preserve\">").append(xml(row)).append("</w:t></w:r></w:p>");
  doc.append("<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\"/></w:sectPr></w:body></w:document>");
  try(ZipOutputStream zip=new ZipOutputStream(new FileOutputStream(out))){
   entry(zip,"[Content_Types].xml","<?xml version=\"1.0\" encoding=\"UTF-8\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>");
   entry(zip,"_rels/.rels","<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>");
   entry(zip,"word/document.xml",doc.toString());
  }
 }
 static void pdf(File file,String title,List<String> rows)throws IOException{
  PdfDocument doc=new PdfDocument();
  try{
   Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);paint.setTextSize(12);paint.setColor(Color.BLACK);
   int n=1,y=55;PdfDocument.Page page=doc.startPage(new PdfDocument.PageInfo.Builder(595,842,n).create());
   List<String> all=new ArrayList<>();all.add(title);all.addAll(rows);
   for(String row:all){String line=row;while(!line.isEmpty()){
    if(y>790){doc.finishPage(page);page=doc.startPage(new PdfDocument.PageInfo.Builder(595,842,++n).create());y=55;}
    int fit=paint.breakText(line,true,495,null);if(fit<=0)fit=1;
    if(fit<line.length()&&Character.isHighSurrogate(line.charAt(fit-1)))fit=Math.max(1,fit-1);
    int end=fit;if(fit<line.length()){int space=line.lastIndexOf(' ',fit-1);if(space>0)end=space;}
    page.getCanvas().drawText(line.substring(0,end),50,y,paint);y+=18;line=line.substring(end).trim();
   }y+=8;}doc.finishPage(page);
   try(OutputStream out=new FileOutputStream(file)){doc.writeTo(out);}
  }finally{doc.close();}
 }
}
